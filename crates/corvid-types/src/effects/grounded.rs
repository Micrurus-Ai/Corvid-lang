//! Provenance analyzer for `Grounded<T>`.
//!
//! Verifies that every agent declared to return `Grounded<T>` has
//! a provenance path from a retrieval-tagged source (a tool whose
//! effect row contains `data: grounded`) through its body to the
//! return value. Without that path, the agent's promise that the
//! output is sourced from real data cannot be statically
//! established and the checker emits `UngroundedReturn`.
//!
//! Extracted from `effects.rs` as part of Phase 20i responsibility
//! decomposition.

use super::analyze::{find_agent, find_prompt, find_tool};
use super::EffectRegistry;
use corvid_ast::DimensionValue;
use corvid_resolve::{Binding, LocalId};
use std::collections::{HashMap, HashSet};

// ---- Provenance analyzer for Grounded<T> ----

/// Result of provenance analysis for one agent.
#[derive(Debug, Clone)]
pub struct ProvenanceResult {
    pub agent_name: String,
    pub return_is_grounded: bool,
    pub grounded_locals: Vec<String>,
    pub ungrounded_return_path: Option<String>,
}

/// Check whether an agent returning `Grounded<T>` has provenance from
/// a `data: grounded` source feeding into its return value. Returns
/// violations for agents that fail the check.
///
/// `imported_grounded` holds the callee position of each call into another
/// module that the checker typed `Grounded<T>`: an imported tool, prompt
/// or agent whose effect row, read in its own module, is `data: grounded`,
/// or whose declared return type is. This pass reads this file's
/// declarations only, so the checker tells it which imported calls are a
/// source.
pub fn check_grounded_returns(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    imported_grounded: &HashSet<corvid_ast::Span>,
) -> Vec<ProvenanceViolation> {
    let mut violations = Vec::new();

    for decl in &file.decls {
        let corvid_ast::Decl::Agent(agent) = decl else {
            continue;
        };

        // Check if the return type is Grounded<T>.
        if !is_grounded_type_ref(&agent.return_ty) {
            continue;
        }

        let mut proof = ReturnProof {
            file,
            resolved,
            registry,
            imported: imported_grounded,
            saw_return: false,
        };
        let mut parameters = HashSet::new();
        for param in &agent.params {
            if holds_grounded_type_ref(&param.ty) {
                proof.assign(&mut parameters, param.name.span, true);
            }
        }
        let result = proof.block(&agent.body, parameters, &mut LoopPaths::default());
        if result.is_err() || !proof.saw_return {
            violations.push(ProvenanceViolation {
                agent_name: agent.name.name.clone(),
                span: result.err().unwrap_or_else(|| agent.return_ty.span()),
                message: format!(
                    "agent `{}` returns `{}` and requires a proven source on every return path",
                    agent.name.name,
                    format_type_ref(&agent.return_ty),
                ),
            });
        }
    }

    violations
}

/// A provenance violation: an agent returns Grounded<T> without proof.
#[derive(Debug, Clone)]
pub struct ProvenanceViolation {
    pub agent_name: String,
    pub span: corvid_ast::Span,
    pub message: String,
}

type Sources = HashSet<LocalId>;

// None denotes an unreachable path. A local has a source at a join only
// if all paths reaching the join have one.
fn join(paths: &mut Option<Sources>, incoming: Option<Sources>) {
    if let Some(incoming) = incoming {
        if let Some(existing) = paths {
            existing.retain(|id| incoming.contains(id));
        } else {
            *paths = Some(incoming);
        }
    }
}

#[derive(Default)]
struct LoopPaths {
    breaks: Option<Sources>,
    continues: Option<Sources>,
}

struct ReturnProof<'a> {
    file: &'a corvid_ast::File,
    resolved: &'a corvid_resolve::Resolved,
    registry: &'a EffectRegistry,
    imported: &'a HashSet<corvid_ast::Span>,
    saw_return: bool,
}

impl ReturnProof<'_> {
    fn sourced(&self, expr: &corvid_ast::Expr, sources: &Sources) -> bool {
        expr_is_grounded(expr, self.file, self.resolved, self.registry, self.imported, sources)
    }

    fn assign(&self, sources: &mut Sources, span: corvid_ast::Span, sourced: bool) {
        if let Some(Binding::Local(id)) = self.resolved.bindings.get(&span) {
            if sourced {
                sources.insert(*id);
            } else {
                sources.remove(id);
            }
        }
    }

    fn block(
        &mut self,
        block: &corvid_ast::Block,
        mut sources: Sources,
        exits: &mut LoopPaths,
    ) -> Result<Option<Sources>, corvid_ast::Span> {
        use corvid_ast::Stmt;
        for stmt in &block.stmts {
            match stmt {
                Stmt::Let { name, ty, value, .. } => {
                    // A local declared with a type that holds `Grounded`
                    // is grounded by its type: nothing but a grounded
                    // source makes a `Grounded` value (provenance through
                    // collections P1).
                    let sourced = self.sourced(value, &sources) || ty.as_ref().is_some_and(holds_grounded_type_ref);
                    self.assign(&mut sources, name.span, sourced);
                }
                Stmt::Assign {
                    target: corvid_ast::Expr::Ident { span, .. },
                    op,
                    value,
                    ..
                } => {
                    let previously_sourced = matches!(self.resolved.bindings.get(span),
                        Some(Binding::Local(id)) if sources.contains(id));
                    let sourced =
                        self.sourced(value, &sources) || (op.is_some() && previously_sourced);
                    self.assign(&mut sources, *span, sourced);
                }
                Stmt::Return { value, span, .. } => {
                    self.saw_return = true;
                    if !value
                        .as_ref()
                        .is_some_and(|value| self.sourced(value, &sources))
                    {
                        return Err(value.as_ref().map_or(*span, |expr| expr.span()));
                    }
                    return Ok(None);
                }
                Stmt::If {
                    then_block,
                    else_block,
                    ..
                } => {
                    let mut next = self.block(then_block, sources.clone(), exits)?;
                    let otherwise = match else_block {
                        Some(block) => self.block(block, sources, exits)?,
                        None => Some(sources),
                    };
                    join(&mut next, otherwise);
                    let Some(next) = next else { return Ok(None) };
                    sources = next;
                }
                Stmt::For { body, .. } | Stmt::While { body, .. } => {
                    // A `for` over grounded items gives a grounded variable
                    // on every iteration (provenance through collections P1).
                    let walked = match stmt {
                        Stmt::For { var, iter, .. } if self.sourced(iter, &sources) => Some(var.span),
                        _ => None,
                    };
                    // Include zero iterations. Recheck the body when a later
                    // iteration may start with fewer proven sources.
                    loop {
                        let mut loop_paths = LoopPaths::default();
                        let mut entry = sources.clone();
                        if let Some(var) = walked {
                            self.assign(&mut entry, var, true);
                        }
                        let mut next = self.block(body, entry, &mut loop_paths)?;
                        join(&mut next, loop_paths.continues);
                        let mut header = sources.clone();
                        if let Some(back_edge) = next {
                            header.retain(|id| back_edge.contains(id));
                        }
                        if header == sources {
                            if let Some(early_exit) = loop_paths.breaks {
                                sources.retain(|id| early_exit.contains(id));
                            }
                            break;
                        }
                        sources = header;
                    }
                }
                Stmt::Break { .. } => {
                    join(&mut exits.breaks, Some(sources));
                    return Ok(None);
                }
                Stmt::Continue { .. } => {
                    join(&mut exits.continues, Some(sources));
                    return Ok(None);
                }
                _ => {}
            }
        }
        Ok(Some(sources))
    }
}

/// Determine if an expression produces a grounded value.
fn expr_is_grounded(
    expr: &corvid_ast::Expr,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    imported: &HashSet<corvid_ast::Span>,
    grounded: &HashSet<LocalId>,
) -> bool {
    match expr {
        corvid_ast::Expr::Call { callee, args, .. } => {
            // A call into another module that the checker typed grounded.
            if imported.contains(&callee.span()) {
                return true;
            }
            // A read of a `grounded` table (embeddings E4c-1, grounded reads
            // GR-2): a query that returns rows, or a `get`.
            if crate::table_ops::table_query_call(callee, args, file, &resolved.symbols, &resolved.bindings)
                .is_some_and(|query| query.yields_grounded())
            {
                return true;
            }
            if crate::table_ops::table_call_target(callee, file, &resolved.symbols, &resolved.bindings)
                .is_some_and(|(table, op)| op.yields_grounded(table))
            {
                return true;
            }
            // A builtin method on a grounded value, or given a grounded
            // argument, is grounded by it (grounded methods GM-1), as an
            // operator is. `unwrap_discarding_sources` is the one method
            // that removes the sources, and is not in the table.
            if let corvid_ast::Expr::FieldAccess { target, field, .. } = &**callee {
                if crate::builtin_methods::BUILTIN_METHOD_NAMES.contains(&field.name.as_str())
                    && (expr_is_grounded(target, file, resolved, registry, imported, grounded)
                        || args.iter().any(|arg| expr_is_grounded(arg, file, resolved, registry, imported, grounded)))
                {
                    return true;
                }
            }
            // Check if callee is a tool/prompt/agent with grounded effects.
            if let corvid_ast::Expr::Ident { span, .. } = &**callee {
                if let Some(corvid_resolve::Binding::Decl(def_id)) = resolved.bindings.get(span) {
                    let entry = resolved.symbols.get(*def_id);
                    match entry.kind {
                        // A record or variant built from grounded values
                        // holds them, so a field read back out of it is
                        // grounded (provenance through collections). Every
                        // argument must be a proven source or a literal:
                        // one unproven argument could be the field that is
                        // read, and the analysis does not know which
                        // field is which.
                        corvid_resolve::DeclKind::Type | corvid_resolve::DeclKind::Variant => {
                            // The declaration says which fields can hold a
                            // grounded value. Each of those must be given
                            // a proven source; a field of a plain type,
                            // such as a `String` label, is not asked.
                            if let Some(fields) = constructor_fields(file, &entry.name, entry.kind).filter(|fields| fields.len() == args.len()) {
                                let mut proven = false;
                                for (arg, field) in args.iter().zip(fields) {
                                    if !may_hold_grounded(&field.ty, file, &mut HashSet::new()) {
                                        continue;
                                    }
                                    if expr_is_grounded(arg, file, resolved, registry, imported, grounded) {
                                        proven = true;
                                    } else if !matches!(arg, corvid_ast::Expr::Literal { .. }) {
                                        return false;
                                    }
                                }
                                return proven;
                            }
                            // No declaration to read (an imported type):
                            // every argument must be proven or a literal.
                            let mut proven = false;
                            for arg in args {
                                if expr_is_grounded(arg, file, resolved, registry, imported, grounded) {
                                    proven = true;
                                } else if !matches!(arg, corvid_ast::Expr::Literal { .. }) {
                                    return false;
                                }
                            }
                            return proven;
                        }
                        corvid_resolve::DeclKind::Tool => {
                            if let Some(tool) = find_tool(file, &entry.name) {
                                // Check if the tool has a grounded effect.
                                if tool_is_grounded(tool, registry) {
                                    return true;
                                }
                            }
                        }
                        corvid_resolve::DeclKind::Prompt => {
                            // A prompt is grounded if its own effect row
                            // carries `data: grounded` (Design X, slice
                            // 2b — promotes the prompt's return type),
                            // OR if any of its args are grounded (the
                            // original args-flow rule: grounded input
                            // produces grounded output).
                            if let Some(prompt) = find_prompt(file, &entry.name) {
                                if effect_row_is_grounded(&prompt.effect_row, registry) {
                                    return true;
                                }
                            }
                            for arg in args {
                                if expr_is_grounded(arg, file, resolved, registry, imported, grounded) {
                                    return true;
                                }
                            }
                        }
                        corvid_resolve::DeclKind::Agent => {
                            // Check if the called agent returns Grounded<T>.
                            if let Some(agent) = find_agent(file, &entry.name) {
                                if is_grounded_type_ref(&agent.return_ty) {
                                    // A callee may return its grounded parameter directly.
                                    // Its contract only applies to arguments with a source.
                                    return agent.params.iter().zip(args).all(|(param, arg)| {
                                        !is_grounded_type_ref(&param.ty)
                                            || expr_is_grounded(
                                                arg, file, resolved, registry, imported, grounded,
                                            )
                                    });
                                }
                                // An agent returning grounded values inside a
                                // collection, as `List<Grounded<T>>`: each
                                // was made by a source, since nothing else
                                // makes a `Grounded` value (provenance
                                // through collections, as for parameters).
                                if holds_grounded_type_ref(&agent.return_ty) {
                                    return true;
                                }
                                // Also check if the agent has grounded effects.
                                for eff in &agent.effect_row.effects {
                                    if let Some(profile) = registry.get(&eff.name.name) {
                                        if profile.dimensions.get("data")
                                            == Some(&DimensionValue::Name("grounded".into()))
                                        {
                                            return true;
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            false
        }
        corvid_ast::Expr::Ident { span, .. } => {
            matches!(resolved.bindings.get(span), Some(Binding::Local(id)) if grounded.contains(id))
        }
        corvid_ast::Expr::FieldAccess { target, .. } => {
            // Field access on a grounded struct is grounded.
            expr_is_grounded(target, file, resolved, registry, imported, grounded)
        }
        corvid_ast::Expr::BinOp {
            op, left, right, ..
        } => {
            // Provenance Propagation contagion law (D1): an operator
            // expression is grounded if either operand is grounded —
            // the reachability-analysis half of the law that
            // `check_binop` enforces at the type level. `&&` / `||`
            // are scoped out of the contagion law (they short-circuit),
            // so they do not propagate grounding, matching the
            // type-level rule.
            if matches!(op, corvid_ast::BinaryOp::And | corvid_ast::BinaryOp::Or) {
                false
            } else {
                expr_is_grounded(left, file, resolved, registry, imported, grounded)
                    || expr_is_grounded(right, file, resolved, registry, imported, grounded)
            }
        }
        corvid_ast::Expr::UnOp { operand, .. } => {
            // Contagion law (D1): a unary operator expression is
            // grounded if its operand is grounded.
            expr_is_grounded(operand, file, resolved, registry, imported, grounded)
        }
        // A list whose items are all proven sources is grounded
        // (provenance through collections P1). Every item, because an item
        // read back out of it is taken as proven: one unproven item among
        // proven ones would be laundered by the others.
        corvid_ast::Expr::List { items, .. } => {
            !items.is_empty() && items.iter().all(|item| expr_is_grounded(item, file, resolved, registry, imported, grounded))
        }
        // An item read out of a grounded list, or a value out of a
        // grounded map; and a read a grounded index or key chose, as an
        // operator is grounded by either operand.
        corvid_ast::Expr::Index { target, index, .. } => {
            expr_is_grounded(target, file, resolved, registry, imported, grounded) || expr_is_grounded(index, file, resolved, registry, imported, grounded)
        }
        // A `match` is a proven source when every arm is. A name an arm's
        // pattern binds out of a grounded scrutinee, such as the row in
        // `Some(row)` of a grounded table's `get`, is grounded with it.
        corvid_ast::Expr::Match { scrutinee, arms, .. } => {
            let from_grounded = expr_is_grounded(scrutinee, file, resolved, registry, imported, grounded);
            !arms.is_empty()
                && arms.iter().all(|arm| {
                    if !from_grounded {
                        return expr_is_grounded(&arm.body, file, resolved, registry, imported, grounded);
                    }
                    let mut with_bound = grounded.clone();
                    bind_pattern_locals(&arm.pattern, &resolved.bindings, &mut with_bound);
                    expr_is_grounded(&arm.body, file, resolved, registry, imported, &with_bound)
                })
        }
        _ => false,
    }
}

/// Add every local `pattern` binds to `grounded`.
pub(crate) fn bind_pattern_locals(pattern: &corvid_ast::Pattern, bindings: &HashMap<corvid_ast::Span, Binding>, grounded: &mut HashSet<LocalId>) {
    use corvid_ast::Pattern;
    let bind = |span: &corvid_ast::Span, grounded: &mut HashSet<LocalId>| {
        if let Some(Binding::Local(id)) = bindings.get(span) {
            grounded.insert(*id);
        }
    };
    match pattern {
        Pattern::Wildcard { .. } | Pattern::Literal { .. } => {}
        Pattern::Name { name, .. } => bind(&name.span, grounded),
        Pattern::At { name, inner, .. } => {
            bind(&name.span, grounded);
            bind_pattern_locals(inner, bindings, grounded);
        }
        Pattern::Variant { args, .. } => {
            for arg in args {
                bind_pattern_locals(arg, bindings, grounded);
            }
        }
        Pattern::Record { fields, .. } => {
            for field in fields {
                match &field.pattern {
                    Some(inner) => bind_pattern_locals(inner, bindings, grounded),
                    None => bind(&field.name.span, grounded),
                }
            }
        }
    }
}

/// Does this effect row carry `data: grounded` — i.e. does a value
/// produced under it carry provenance?
///
/// The single source of truth for "is this grounded," shared by the
/// provenance-reachability analysis (this module) and the
/// typechecker's Design X return-type wrapping (`check_*_call` in
/// `checker/call.rs`). The built-in `retrieval` effect is grounded by
/// definition; user effects are grounded iff their `data` dimension
/// resolves to `grounded` in the registry.
pub fn effect_row_is_grounded(
    effect_row: &corvid_ast::EffectRow,
    registry: &EffectRegistry,
) -> bool {
    effect_row.effects.iter().any(|eff| {
        eff.name.name == "retrieval"
            || registry
                .get(&eff.name.name)
                .map(|profile| {
                    profile.dimensions.get("data") == Some(&DimensionValue::Name("grounded".into()))
                })
                .unwrap_or(false)
    })
}

fn tool_is_grounded(tool: &corvid_ast::ToolDecl, registry: &EffectRegistry) -> bool {
    effect_row_is_grounded(&tool.effect_row, registry)
}

fn is_grounded_type_ref(ty: &corvid_ast::TypeRef) -> bool {
    matches!(ty, corvid_ast::TypeRef::Generic { name, args, .. }
        if name.name == "Grounded" && args.len() == 1)
}

/// Whether a written type holds `Grounded` anywhere: `Grounded<T>`, or a
/// list, option or other generic of one (provenance through collections
/// P1). Every value of it carries sources, because only a grounded source
/// makes a `Grounded` value.
fn holds_grounded_type_ref(ty: &corvid_ast::TypeRef) -> bool {
    match ty {
        corvid_ast::TypeRef::Generic { args, .. } => is_grounded_type_ref(ty) || args.iter().any(holds_grounded_type_ref),
        _ => false,
    }
}

/// The declared fields a constructor call fills, in order: a record's, or
/// one variant's of a sum type. `None` when the file does not declare it.
fn constructor_fields<'a>(
    file: &'a corvid_ast::File,
    name: &str,
    kind: corvid_resolve::DeclKind,
) -> Option<&'a [corvid_ast::Field]> {
    file.decls.iter().find_map(|decl| {
        let corvid_ast::Decl::Type(declared) = decl else { return None };
        match kind {
            corvid_resolve::DeclKind::Type => (declared.name.name == name && declared.variants.is_empty()).then_some(&declared.fields[..]),
            _ => declared.variants.iter().find(|variant| variant.name.name == name).map(|variant| &variant.fields[..]),
        }
    })
}

/// Whether a value of the written type can hold a grounded value: the
/// type says `Grounded`, or names a declared type one of whose fields can.
/// A built-in plain type cannot. `seen` stops a type that names itself.
fn may_hold_grounded<'a>(ty: &'a corvid_ast::TypeRef, file: &'a corvid_ast::File, seen: &mut HashSet<&'a str>) -> bool {
    match ty {
        corvid_ast::TypeRef::Generic { args, .. } => {
            is_grounded_type_ref(ty) || args.iter().any(|arg| may_hold_grounded(arg, file, seen))
        }
        corvid_ast::TypeRef::Named { name, .. } => {
            if !seen.insert(name.name.as_str()) {
                return false;
            }
            file.decls.iter().any(|decl| {
                let corvid_ast::Decl::Type(declared) = decl else { return false };
                declared.name.name == name.name
                    && (declared.alias.as_ref().is_some_and(|alias| may_hold_grounded(alias, file, seen))
                        || declared.fields.iter().any(|field| may_hold_grounded(&field.ty, file, seen))
                        || declared.variants.iter().flat_map(|variant| &variant.fields).any(|field| may_hold_grounded(&field.ty, file, seen)))
            })
        }
        // A weak reference, a function, a tensor or a qualified name from
        // another module: not read here, so taken as able to hold one.
        _ => true,
    }
}

fn format_type_ref(ty: &corvid_ast::TypeRef) -> String {
    ty.source_text()
}

/// Slice 50i — does this effect row mark its results as UNTRUSTED
/// content (`data: untrusted`)? The taint mirror of
/// [`effect_row_is_grounded`].
pub fn effect_row_is_untrusted(
    effect_row: &corvid_ast::EffectRow,
    registry: &EffectRegistry,
) -> bool {
    effect_row.effects.iter().any(|eff| {
        registry
            .get(&eff.name.name)
            .map(|profile| {
                profile.dimensions.get("data") == Some(&DimensionValue::Name("untrusted".into()))
            })
            .unwrap_or(false)
    })
}
