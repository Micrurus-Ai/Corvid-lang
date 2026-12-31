//! Call-graph effect analyzer.
//!
//! Walks each agent body, collects the effects used by every tool /
//! prompt / agent it calls, composes those per dimension via the
//! registry's archetype rules, and records any constraint violations.
//! `collect_body_capabilities` does the parallel walk for the
//! `capability` dimension (Max-composed through the call graph to
//! gate prompt dispatch).
//!
//! Extracted from `effects.rs` as part of Phase 20i responsibility
//! decomposition.

use super::compose::capability_max;
use super::{ComposedProfile, ConstraintViolation, EffectRegistry};
use corvid_ast::DimensionValue;
use corvid_resolve::DefId;
use std::collections::{HashMap, HashSet};

// ---- Call-graph effect analyzer ----

/// Per-agent inferred effect profile: the union of all effects used
/// by tools/prompts/agents called in the agent's body.
#[derive(Debug, Clone)]
pub struct AgentEffectSummary {
    pub agent_def_id: DefId,
    pub agent_name: String,
    pub declared_effects: Vec<String>,
    pub inferred_effects: Vec<String>,
    pub composed: ComposedProfile,
    pub violations: Vec<ConstraintViolation>,
    /// An effect this agent reaches, in this file or a module it calls
    /// into, whose trust is `autonomous_if_confident(...)`: a call gated
    /// on how sure a model was of its arguments.
    pub confidence_gate: Option<String>,
}

/// Analyze all agents in the file and produce per-agent effect summaries.
///
/// A call into another `.cor` module is not followed: use
/// [`analyze_effects_with_imports`] for a program with imports, as the
/// checker does, so an imported tool's effects count.
///
/// `methods` is the checker's [`Checked::method_calls`](crate::Checked):
/// what each call written as a method reaches, so a tool, prompt or agent
/// called as `value.name(...)` counts as it does called by name.
pub fn analyze_effects(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    methods: &super::MethodCalls,
) -> Vec<AgentEffectSummary> {
    analyze_effects_with_imports(file, resolved, registry, None, methods)
}

/// The effects each agent declared in an imported `module` reaches, by the
/// analysis an agent's own constraints are held to: through the calls it
/// makes by name, as a method (the module's own record of its method
/// calls, [`corvid_resolve::ResolvedModule::method_calls`]) and into the
/// modules it imports, each read with its own module's effects.
///
/// `import ... requires @trust(...)` is checked against it, and the
/// module's semantic summary (what `corvid import-summary`, `corvid audit`
/// and the package registry show and publish) is made from it, so what a
/// module is said to do and what the checker holds it to are one answer.
/// A module whose method calls are not recorded yet has none followed;
/// [`crate::checker::record_imported_method_calls`] records them.
pub fn module_agent_effects(
    module: &corvid_resolve::ResolvedModule,
    all_modules: &HashMap<std::path::PathBuf, corvid_resolve::ResolvedModule>,
    config: Option<&crate::config::CorvidConfig>,
) -> Vec<AgentEffectSummary> {
    let registry = crate::checker::module_effect_registry(module, all_modules, config);
    let there = super::cost::CostImports { all_modules, here: module.imports.clone(), config };
    analyze_effects_with_imports(
        &module.file,
        &module.resolved,
        &registry,
        Some(&there),
        super::module_method_calls(module),
    )
}

/// [`analyze_effects`], following each call into an imported module, through
/// a `use` name or `alias.name`: the callee's effects are read in its own
/// module, with that module's registry, so a private effect a public tool
/// uses still counts, and an agent's effect constraints hold across a
/// project. Without it an `@trust(autonomous)` agent could reach a tool that
/// needs a person by importing it. A module that did not load leaves no
/// effects to add; the cost analysis already reports it as unbounded.
///
/// A method called inside an imported module is followed by the module's
/// own record of its method calls ([`corvid_resolve::ResolvedModule::method_calls`]),
/// which the checker fills before it runs this.
pub fn analyze_effects_with_imports(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    imports: Option<&super::cost::CostImports<'_>>,
    methods: &super::MethodCalls,
) -> Vec<AgentEffectSummary> {
    let mut direct = HashMap::new();
    let mut agents = Vec::new();
    for decl in &file.decls {
        let corvid_ast::Decl::Agent(agent) = decl else { continue };
        let Some(id) = resolved.symbols.lookup_def(&agent.name.name) else { continue };
        let mut effects = BodyEffects::default();
        collect_body_effects(&agent.body, file, resolved, methods, &mut effects);
        direct.insert(id, effects);
        agents.push((id, agent));
    }
    // An agent declared as a method is reached through a call of it.
    for (id, agent) in super::method_agents(file, resolved) {
        let mut effects = BodyEffects::default();
        collect_body_effects(&agent.body, file, resolved, methods, &mut effects);
        direct.insert(id, effects);
    }

    let mut summaries = Vec::new();
    for (def_id, agent) in agents {
        let mut pending = vec![def_id];
        let mut seen = HashSet::new();
        let mut effect_names = Vec::new();
        let mut imported_calls = Vec::new();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(body) = direct.get(&id) {
                effect_names.extend(body.names.iter().cloned());
                pending.extend(body.agents.iter().copied());
                imported_calls.extend(body.imported.iter().cloned());
            }
        }
        effect_names.sort();
        effect_names.dedup();

        // Compose the dimensional profile.
        let refs: Vec<&str> = effect_names.iter().map(|s| s.as_str()).collect();
        let mut composed = registry.compose(&refs);
        let gated = confidence_gated_effect;
        let mut confidence_gate = gated(registry, &effect_names);
        // Each imported callee's effects, read in its own module.
        if let Some(imports) = imports {
            let mut visited = HashSet::new();
            for call in &imported_calls {
                for (module_registry, names) in imported_effects(call, imports, &mut visited) {
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    registry.layer_effects(&mut composed, &module_registry, &refs);
                    if confidence_gate.is_none() {
                        confidence_gate = gated(&module_registry, &names);
                    }
                    effect_names.extend(names);
                }
            }
            effect_names.sort();
            effect_names.dedup();
        }

        // Phase 20h: collect capability requirements from every
        // prompt call in the body and Max-compose them into the
        // agent's `capability` dimension. A prompt's `requires:
        // <level>` clause sets the minimum model capability its
        // dispatch needs; the agent-level composed requirement is
        // the strictest capability any call needs.
        let mut capabilities = Capabilities::default();
        capabilities.visited.insert(def_id);
        collect_body_capabilities(&agent.body, file, resolved, methods, &mut capabilities);
        if !capabilities.names.is_empty() {
            let mut iter = capabilities.names.into_iter();
            let mut acc = iter.next().unwrap();
            for next in iter {
                acc = capability_max(&acc, &next).to_string();
            }
            composed
                .dimensions
                .insert("capability".into(), DimensionValue::Name(acc));
        }

        // Check constraints.
        let violations = registry.check_constraints(&composed, &agent.constraints);

        // Declared effects from the agent's `uses` clause.
        let declared: Vec<String> = agent
            .effect_row
            .effects
            .iter()
            .map(|e| e.name.name.clone())
            .collect();

        summaries.push(AgentEffectSummary {
            agent_def_id: def_id,
            agent_name: agent.name.name.clone(),
            declared_effects: declared,
            inferred_effects: effect_names,
            composed,
            violations,
            confidence_gate,
        });
    }

    summaries
}

#[derive(Default)]
pub(super) struct BodyEffects {
    names: Vec<String>,
    pub(super) agents: Vec<DefId>,
    /// Calls into another `.cor` module, resolved after the walk.
    pub(super) imported: Vec<ImportedCall>,
    /// The first question to a person the body itself writes, `ask` or
    /// `choose`. Kept apart from `names`, where the `human` effect it adds
    /// is also what an agent's `uses human` adds without asking anyone.
    pub(super) asks: Option<&'static str>,
}

/// A call into another `.cor` module, as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum ImportedCall {
    /// `name(...)`, for a name `import ... use name` lifted.
    Use(String),
    /// `alias.name(...)`, for `import ... as alias`.
    Alias { alias: String, name: String },
}

/// The effect names an imported call's callee uses, each with the registry
/// of the module that declares them: a tool's or prompt's effect row, or
/// an agent's whole body in its module, its own imported calls followed.
fn imported_effects(
    call: &ImportedCall,
    imports: &super::cost::CostImports<'_>,
    visited: &mut HashSet<(std::path::PathBuf, String)>,
) -> Vec<(EffectRegistry, Vec<String>)> {
    let Some((module, name, kind)) = imported_target(call, imports) else { return Vec::new() };
    module_callee_effects(module, name, kind, imports, visited)
}

/// The declaration an imported call reaches: the module that declares it,
/// its name there and its kind. `None` when the module did not load or
/// does not export the name.
pub(super) fn imported_target<'m>(
    call: &ImportedCall,
    imports: &super::cost::CostImports<'m>,
) -> Option<(&'m corvid_resolve::ResolvedModule, String, corvid_resolve::DeclKind)> {
    match call {
        ImportedCall::Use(name) => imports
            .here
            .uses
            .get(name)
            .and_then(|used| Some((imports.module(&used.module_path)?, used.export.name.clone(), used.export.kind))),
        ImportedCall::Alias { alias, name } => imports.here.aliases.get(alias).and_then(|path| {
            let module = imports.module(path)?;
            let export = module.exports.get(name)?;
            Some((module, export.name.clone(), export.kind))
        }),
    }
}

/// The declaration a call's `callee`, written in `file`, reaches in
/// another `.cor` module: the module, the name there and its kind. `None`
/// for a call that is not into a module, or into one that did not load.
pub(crate) fn imported_callee<'m>(
    callee: &corvid_ast::Expr,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    imports: &super::cost::CostImports<'m>,
) -> Option<(&'m corvid_resolve::ResolvedModule, String, corvid_resolve::DeclKind)> {
    imported_target(&imported_call(callee, file, resolved)?, imports)
}

/// The first of `names` whose trust, in `registry`, is
/// `autonomous_if_confident(...)`: a call gated on how sure a model was of
/// its arguments, which asks a person when it was not sure enough.
pub(crate) fn confidence_gated_effect(registry: &EffectRegistry, names: &[String]) -> Option<String> {
    names
        .iter()
        .find(|name| {
            registry.get(name.as_str()).is_some_and(|profile| {
                matches!(profile.dimensions.get("trust"), Some(DimensionValue::ConfidenceGated { .. }))
            })
        })
        .cloned()
}

/// [`imported_effects`] for a callee already resolved to the `module` that
/// declares it.
fn module_callee_effects(
    module: &corvid_resolve::ResolvedModule,
    name: String,
    kind: corvid_resolve::DeclKind,
    imports: &super::cost::CostImports<'_>,
    visited: &mut HashSet<(std::path::PathBuf, String)>,
) -> Vec<(EffectRegistry, Vec<String>)> {
    if !visited.insert((module.path.clone(), name.clone())) {
        return Vec::new();
    }
    let module_registry = crate::checker::module_effect_registry(module, imports.all_modules, imports.config);
    let file = module.file.as_ref();
    let mut names = Vec::new();
    let mut nested = Vec::new();
    match kind {
        corvid_resolve::DeclKind::Tool => {
            if let Some(tool) = find_tool(file, &name) {
                names.extend(tool.effect_row.effects.iter().map(|e| e.name.name.clone()));
                if matches!(tool.effect, corvid_ast::Effect::Dangerous) {
                    names.push("dangerous".into());
                }
            }
        }
        corvid_resolve::DeclKind::Prompt => {
            if let Some(prompt) = find_prompt(file, &name) {
                names.extend(prompt.effect_row.effects.iter().map(|e| e.name.name.clone()));
            }
        }
        corvid_resolve::DeclKind::Agent => {
            // The agent and every agent of its module it reaches, by name or
            // as a method, by the module's own record of its method calls.
            let methods = super::module_method_calls(module);
            let mut pending: Vec<DefId> = module.resolved.symbols.lookup_def(&name).into_iter().collect();
            let mut seen = HashSet::new();
            while let Some(id) = pending.pop() {
                if !seen.insert(id) {
                    continue;
                }
                let Some((agent, _)) = super::agent_decl(file, &module.resolved, id) else { continue };
                let mut body = BodyEffects::default();
                collect_body_effects(&agent.body, file, &module.resolved, methods, &mut body);
                names.extend(agent.effect_row.effects.iter().map(|e| e.name.name.clone()));
                names.extend(body.names);
                pending.extend(body.agents.iter().copied());
                nested.extend(body.imported);
            }
        }
        _ => {}
    }
    let mut found = vec![(module_registry, names)];
    if !nested.is_empty() {
        let there = super::cost::CostImports { all_modules: imports.all_modules, here: module.imports.clone(), config: imports.config };
        for call in &nested {
            found.extend(imported_effects(call, &there, visited));
        }
    }
    found
}

/// Whether any of `effects` needs an approval where it is declared: a
/// dangerous tool, or an effect whose trust tier requires a person.
fn needs_approval(effects: &[(EffectRegistry, Vec<String>)]) -> bool {
    effects.iter().any(|(registry, names)| {
        names.iter().any(|name| name == "dangerous" || super::effect_requires_approval(name, registry))
    })
}

/// Whether the declaration `name` of `module` reaches a call that needs an
/// approval: itself, for a tool, or anywhere in its body and the agents it
/// calls, across the modules they call into, for an agent. What a branch
/// chosen by untrusted data must not reach through a call into a module
/// (tainted methods TM-1).
pub fn module_callee_needs_approval(
    module: &corvid_resolve::ResolvedModule,
    name: &str,
    kind: corvid_resolve::DeclKind,
    imports: &super::cost::CostImports<'_>,
) -> bool {
    needs_approval(&module_callee_effects(module, name.to_string(), kind, imports, &mut HashSet::new()))
}

/// The name of the call into another module that `callee` makes, when
/// that call reaches one that needs an approval
/// ([`module_callee_needs_approval`]).
pub fn imported_call_needing_approval(
    callee: &corvid_ast::Expr,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    imports: &super::cost::CostImports<'_>,
) -> Option<String> {
    let call = imported_call(callee, file, resolved)?;
    needs_approval(&imported_effects(&call, imports, &mut HashSet::new())).then(|| match call {
        ImportedCall::Use(name) => name,
        ImportedCall::Alias { alias, name } => format!("{alias}.{name}"),
    })
}

/// The call `callee` makes into another `.cor` module, if it is one.
fn imported_call(callee: &corvid_ast::Expr, file: &corvid_ast::File, resolved: &corvid_resolve::Resolved) -> Option<ImportedCall> {
    use corvid_resolve::{Binding, DeclKind};
    let decl_of = |ident: &corvid_ast::Ident| match resolved.bindings.get(&ident.span) {
        Some(Binding::Decl(id)) => Some(resolved.symbols.get(*id)),
        _ => None,
    };
    match callee {
        corvid_ast::Expr::Ident { name, .. } => {
            let entry = decl_of(name)?;
            (entry.kind == DeclKind::ImportedUse).then(|| ImportedCall::Use(entry.name.clone()))
        }
        corvid_ast::Expr::FieldAccess { target, field, .. } => {
            let corvid_ast::Expr::Ident { name: alias, .. } = target.as_ref() else { return None };
            let entry = decl_of(alias)?;
            if entry.kind != DeclKind::Import {
                return None;
            }
            let corvid_import = file.decls.iter().any(|decl| {
                matches!(decl, corvid_ast::Decl::Import(import)
                    if import.span == entry.span
                        && !matches!(import.source, corvid_ast::ImportSource::Python | corvid_ast::ImportSource::Model))
            });
            corvid_import.then(|| ImportedCall::Alias { alias: alias.name.clone(), name: field.name.clone() })
        }
        _ => None,
    }
}

/// A tool, prompt or agent of this file that a call reaches.
enum CalleeDecl<'a> {
    Tool(CalledTool<'a>),
    Prompt(&'a corvid_ast::PromptDecl),
    Agent(DefId, &'a corvid_ast::AgentDecl),
}

/// The declaration of this file a call of `callee` reaches: by its name,
/// `drain(account)`, or as a method the checker resolved,
/// `account.drain()`. Both are the same call to the analyses.
fn callee_decl<'a>(
    callee: &corvid_ast::Expr,
    file: &'a corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
) -> Option<CalleeDecl<'a>> {
    if let Some(def_id) = super::method_call_target(callee, methods) {
        let method = super::method_decl(file, resolved, def_id)?;
        return match method.kind {
            corvid_ast::ExtendMethodKind::Tool(tool) => Some(CalleeDecl::Tool(tool.into())),
            corvid_ast::ExtendMethodKind::Prompt(prompt) => Some(CalleeDecl::Prompt(prompt)),
            corvid_ast::ExtendMethodKind::Agent(agent) => Some(CalleeDecl::Agent(def_id, agent)),
        };
    }
    let corvid_ast::Expr::Ident { name, .. } = callee else { return None };
    let Some(corvid_resolve::Binding::Decl(def_id)) = resolved.bindings.get(&name.span) else { return None };
    let entry = resolved.symbols.get(*def_id);
    match entry.kind {
        corvid_resolve::DeclKind::Tool => find_tool(file, &entry.name).map(CalleeDecl::Tool),
        corvid_resolve::DeclKind::Prompt => find_prompt(file, &entry.name).map(CalleeDecl::Prompt),
        corvid_resolve::DeclKind::Agent => find_agent(file, &entry.name).map(|agent| CalleeDecl::Agent(*def_id, agent)),
        _ => None,
    }
}

pub(super) fn collect_body_effects(
    block: &corvid_ast::Block,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
    effects: &mut BodyEffects,
) {
    for stmt in &block.stmts {
        collect_stmt_effects(stmt, file, resolved, methods, effects);
    }
}

/// The capabilities a body's prompt calls require, and the agents whose
/// bodies the walk has entered.
#[derive(Default)]
struct Capabilities {
    names: Vec<String>,
    visited: std::collections::HashSet<DefId>,
}

/// Phase 20h: walk a block and collect the `capability_required`
/// string from every prompt call. Mirrors `collect_body_effects`'s
/// recursion pattern but looks at prompt-level attributes instead of
/// effect-row references.
fn collect_body_capabilities(
    block: &corvid_ast::Block,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
    caps: &mut Capabilities,
) {
    for stmt in &block.stmts {
        collect_stmt_capabilities(stmt, file, resolved, methods, caps);
    }
}

fn collect_stmt_capabilities(
    stmt: &corvid_ast::Stmt,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
    caps: &mut Capabilities,
) {
    match stmt {
        corvid_ast::Stmt::Let { value, .. } => {
            collect_expr_capabilities(value, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::Return { value: Some(v), .. } => {
            collect_expr_capabilities(v, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::Return { value: None, .. } => {}
        corvid_ast::Stmt::Yield { value, .. } => {
            collect_expr_capabilities(value, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            collect_expr_capabilities(cond, file, resolved, methods, caps);
            collect_body_capabilities(then_block, file, resolved, methods, caps);
            if let Some(eb) = else_block {
                collect_body_capabilities(eb, file, resolved, methods, caps);
            }
        }
        corvid_ast::Stmt::For { iter, body, .. } => {
            collect_expr_capabilities(iter, file, resolved, methods, caps);
            collect_body_capabilities(body, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::Atomic { body, .. } => {
            collect_body_capabilities(body, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::While { cond, body, .. } => {
            collect_expr_capabilities(cond, file, resolved, methods, caps);
            collect_body_capabilities(body, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::Destructure { value, .. } => {
            collect_expr_capabilities(value, file, resolved, methods, caps);
        }
        corvid_ast::Stmt::Parallel { arms, .. } => {
            for arm in arms {
                collect_expr_capabilities(&arm.call, file, resolved, methods, caps);
            }
        }
        corvid_ast::Stmt::Break { .. }
        | corvid_ast::Stmt::Continue { .. }
        | corvid_ast::Stmt::Pass { .. } => {}
        corvid_ast::Stmt::Expr { expr, .. } => {
            collect_expr_capabilities(expr, file, resolved, methods, caps);
        }
        _ => {}
    }
}

fn collect_expr_capabilities(
    expr: &corvid_ast::Expr,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
    caps: &mut Capabilities,
) {
    match expr {
        corvid_ast::Expr::Call { callee, args, .. } => {
            match callee_decl(callee, file, resolved, methods) {
                Some(CalleeDecl::Prompt(prompt)) => {
                    if let Some(req) = &prompt.capability_required {
                        caps.names.push(req.name.clone());
                    }
                }
                // Each agent's body is walked once: a recursive agent
                // (or two calling each other) used to recurse here
                // until the compiler overflowed its stack.
                Some(CalleeDecl::Agent(def_id, agent)) if caps.visited.insert(def_id) => {
                    collect_body_capabilities(&agent.body, file, resolved, methods, caps);
                }
                _ => {}
            }
            collect_expr_capabilities(callee, file, resolved, methods, caps);
            for arg in args {
                collect_expr_capabilities(arg, file, resolved, methods, caps);
            }
        }
        corvid_ast::Expr::FieldAccess { target, .. } => {
            collect_expr_capabilities(target, file, resolved, methods, caps);
        }
        corvid_ast::Expr::BinOp { left, right, .. } => {
            collect_expr_capabilities(left, file, resolved, methods, caps);
            collect_expr_capabilities(right, file, resolved, methods, caps);
        }
        corvid_ast::Expr::UnOp { operand, .. } => {
            collect_expr_capabilities(operand, file, resolved, methods, caps);
        }
        _ => {}
    }
}

fn collect_stmt_effects(
    stmt: &corvid_ast::Stmt,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
    effects: &mut BodyEffects,
) {
    match stmt {
        corvid_ast::Stmt::Let { value, .. } => {
            collect_expr_effects(value, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::Return { value: Some(v), .. } => {
            collect_expr_effects(v, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::Return { value: None, .. } => {}
        corvid_ast::Stmt::Yield { value, .. } => {
            collect_expr_effects(value, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            collect_expr_effects(cond, file, resolved, methods, effects);
            collect_body_effects(then_block, file, resolved, methods, effects);
            if let Some(eb) = else_block {
                collect_body_effects(eb, file, resolved, methods, effects);
            }
        }
        corvid_ast::Stmt::For { iter, body, .. } => {
            collect_expr_effects(iter, file, resolved, methods, effects);
            collect_body_effects(body, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::Atomic { body, .. } => {
            collect_body_effects(body, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::While { cond, body, .. } => {
            collect_expr_effects(cond, file, resolved, methods, effects);
            collect_body_effects(body, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::Destructure { value, .. } => {
            collect_expr_effects(value, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::Parallel { arms, .. } => {
            for arm in arms {
                collect_expr_effects(&arm.call, file, resolved, methods, effects);
            }
        }
        corvid_ast::Stmt::Break { .. }
        | corvid_ast::Stmt::Continue { .. }
        | corvid_ast::Stmt::Pass { .. } => {}
        corvid_ast::Stmt::Approve { action, .. } => {
            effects.names.push("approve".into());
            if let corvid_ast::Expr::Call { args, .. } = action {
                for arg in args {
                    collect_expr_effects(arg, file, resolved, methods, effects);
                }
            } else {
                collect_expr_effects(action, file, resolved, methods, effects);
            }
        }
        corvid_ast::Stmt::Expr { expr, .. } => {
            collect_expr_effects(expr, file, resolved, methods, effects);
        }
        corvid_ast::Stmt::Assign { target, value, .. } => {
            collect_expr_effects(target, file, resolved, methods, effects);
            collect_expr_effects(value, file, resolved, methods, effects);
        }
    }
}

pub(super) fn collect_expr_effects(
    expr: &corvid_ast::Expr,
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    methods: &super::MethodCalls,
    effects: &mut BodyEffects,
) {
    match expr {
        corvid_ast::Expr::Call { callee, args, .. } => {
            // `Shelf.save(row)` uses the built-in database effects (B09).
            if let Some((_, op)) = crate::table_call_target(callee, file, &resolved.symbols, &resolved.bindings) {
                effects.names.push(op.effect().into());
            }
            if crate::table_ops::table_query_call(callee, args, file, &resolved.symbols, &resolved.bindings).is_some() {
                effects.names.push(crate::TableOp::Get.effect().into());
            }
            if let Some((import, _)) = python_call_target(callee, file, &resolved.symbols, &resolved.bindings) {
                effects.names.extend(import.effect_row.effects.iter().map(|e| e.name.name.clone()));
            }
            if let Some(call) = imported_call(callee, file, resolved) {
                effects.imported.push(call);
            }
            // The tool, prompt or agent the call reaches, by name or as a
            // method, and the effects it declares.
            match callee_decl(callee, file, resolved, methods) {
                Some(CalleeDecl::Tool(tool)) => {
                    effects.names.extend(tool.effect_row.effects.iter().map(|e| e.name.name.clone()));
                    // Legacy: dangerous → implicit "dangerous" effect
                    if matches!(tool.effect, corvid_ast::Effect::Dangerous) {
                        effects.names.push("dangerous".into());
                    }
                }
                Some(CalleeDecl::Prompt(prompt)) => {
                    effects.names.extend(prompt.effect_row.effects.iter().map(|e| e.name.name.clone()));
                }
                Some(CalleeDecl::Agent(def_id, agent)) => {
                    effects.agents.push(def_id);
                    effects.names.extend(agent.effect_row.effects.iter().map(|e| e.name.name.clone()));
                }
                None => {}
            }
            if let corvid_ast::Expr::Ident { span, .. } = &**callee {
                if let Some(corvid_resolve::Binding::BuiltIn(
                    builtin @ (corvid_resolve::BuiltIn::Ask | corvid_resolve::BuiltIn::Choose),
                )) = resolved.bindings.get(span)
                {
                    effects.names.push("human".into());
                    let written = if matches!(builtin, corvid_resolve::BuiltIn::Ask) { "ask" } else { "choose" };
                    effects.asks.get_or_insert(written);
                }
            }
            collect_expr_effects(callee, file, resolved, methods, effects);
            for arg in args {
                collect_expr_effects(arg, file, resolved, methods, effects);
            }
        }
        corvid_ast::Expr::FieldAccess { target, .. } => {
            collect_expr_effects(target, file, resolved, methods, effects);
        }
        corvid_ast::Expr::Index { target, index, .. } => {
            collect_expr_effects(target, file, resolved, methods, effects);
            collect_expr_effects(index, file, resolved, methods, effects);
        }
        corvid_ast::Expr::BinOp { left, right, .. } => {
            collect_expr_effects(left, file, resolved, methods, effects);
            collect_expr_effects(right, file, resolved, methods, effects);
        }
        corvid_ast::Expr::UnOp { operand, .. } => {
            collect_expr_effects(operand, file, resolved, methods, effects);
        }
        corvid_ast::Expr::List { items, .. } => {
            for item in items {
                collect_expr_effects(item, file, resolved, methods, effects);
            }
        }
        corvid_ast::Expr::TryPropagate { inner, .. } => {
            collect_expr_effects(inner, file, resolved, methods, effects);
        }
        corvid_ast::Expr::TryRetry { body, fallback, .. } => {
            collect_expr_effects(body, file, resolved, methods, effects);
            if let Some(fallback) = fallback {
                collect_expr_effects(fallback, file, resolved, methods, effects);
            }
        }
        corvid_ast::Expr::MapLiteral { entries, .. } => {
            for (key, value) in entries {
                collect_expr_effects(key, file, resolved, methods, effects);
                collect_expr_effects(value, file, resolved, methods, effects);
            }
        }
        corvid_ast::Expr::Match { scrutinee, arms, .. } => {
            collect_expr_effects(scrutinee, file, resolved, methods, effects);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_expr_effects(guard, file, resolved, methods, effects);
                }
                collect_expr_effects(&arm.body, file, resolved, methods, effects);
            }
        }
        corvid_ast::Expr::StructLiteral { fields, spread, .. } => {
            for field in fields {
                if let Some(value) = &field.value {
                    collect_expr_effects(value, file, resolved, methods, effects);
                }
            }
            if let Some(base) = spread {
                collect_expr_effects(base, file, resolved, methods, effects);
            }
        }
        corvid_ast::Expr::TrustBoundary { inner, .. } | corvid_ast::Expr::Lambda { body: inner, .. } => {
            collect_expr_effects(inner, file, resolved, methods, effects);
        }
        corvid_ast::Expr::ParallelFor { iterable, limit, body, .. } => {
            collect_expr_effects(iterable, file, resolved, methods, effects);
            collect_expr_effects(limit, file, resolved, methods, effects);
            collect_expr_effects(body, file, resolved, methods, effects);
        }
        corvid_ast::Expr::Replay { trace, arms, else_body, .. } => {
            collect_expr_effects(trace, file, resolved, methods, effects);
            for arm in arms {
                collect_expr_effects(&arm.body, file, resolved, methods, effects);
            }
            collect_expr_effects(else_body, file, resolved, methods, effects);
        }
        corvid_ast::Expr::Ident { .. } | corvid_ast::Expr::Literal { .. } => {}
    }
}

/// Resolve a typed Python member using the receiver's lexical binding.
pub(crate) fn python_call_target<'a>(
    callee: &corvid_ast::Expr,
    file: &'a corvid_ast::File,
    symbols: &corvid_resolve::SymbolTable,
    bindings: &std::collections::HashMap<corvid_ast::Span, corvid_resolve::Binding>,
) -> Option<(&'a corvid_ast::ImportDecl, &'a corvid_ast::PythonFunctionSignature)> {
    use corvid_ast::{Decl, Expr, ImportSource};
    use corvid_resolve::{Binding, DeclKind};

    let Expr::FieldAccess { target, field, .. } = callee else { return None };
    let Expr::Ident { name, .. } = target.as_ref() else { return None };
    let Binding::Decl(id) = bindings.get(&name.span)? else { return None };
    let entry = symbols.get(*id);
    if entry.kind != DeclKind::Import {
        return None;
    }
    file.decls.iter().find_map(|decl| {
        let Decl::Import(import) = decl else { return None };
        if import.span != entry.span || import.source != ImportSource::Python {
            return None;
        }
        let function = import.python_functions.iter().find(|f| f.name.name == field.name)?;
        Some((import, function))
    })
}

/// What a call of a tool is judged by, whichever way the tool is written:
/// as a `tool`, or as an operation of a `connector`. Both resolve as
/// `DeclKind::Tool`, and a call of one is a call of the other to every
/// analysis.
#[derive(Clone, Copy)]
pub(crate) struct CalledTool<'a> {
    pub effect: corvid_ast::Effect,
    pub effect_row: &'a corvid_ast::EffectRow,
}

impl<'a> From<&'a corvid_ast::ToolDecl> for CalledTool<'a> {
    fn from(tool: &'a corvid_ast::ToolDecl) -> Self {
        Self { effect: tool.effect, effect_row: &tool.effect_row }
    }
}

impl<'a> From<&'a corvid_ast::OperationDecl> for CalledTool<'a> {
    fn from(op: &'a corvid_ast::OperationDecl) -> Self {
        Self { effect: op.effect, effect_row: &op.effect_row }
    }
}

/// The tool `name` of `file`, a connector's operation among them. An
/// analysis that saw only `tool` declarations dropped every operation, so
/// `@budget`, then `@reversible` and the confidence gate, let through what
/// they refuse of a tool.
pub(crate) fn find_tool<'a>(file: &'a corvid_ast::File, name: &str) -> Option<CalledTool<'a>> {
    file.decls
        .iter()
        .find_map(|d| match d {
            corvid_ast::Decl::Tool(t) if t.name.name == name => Some(t.into()),
            _ => None,
        })
        .or_else(|| find_connector_operation(file, name).map(CalledTool::from))
}

/// The connector operation `name`, for what only an operation has: the
/// requests one call of it makes.
pub(super) fn find_connector_operation<'a>(
    file: &'a corvid_ast::File,
    name: &str,
) -> Option<&'a corvid_ast::OperationDecl> {
    file.decls.iter().find_map(|d| match d {
        corvid_ast::Decl::Connector(c) => c.operations.iter().find(|op| op.name.name == name),
        _ => None,
    })
}

/// The connector an operation belongs to. Reliability (`retry:`) is
/// declared on the CONNECTOR but multiplies the cost of each operation
/// call, so the budget analysis needs both.
pub(super) fn find_connector_of_operation<'a>(
    file: &'a corvid_ast::File,
    name: &str,
) -> Option<&'a corvid_ast::ConnectorDecl> {
    file.decls.iter().find_map(|d| match d {
        corvid_ast::Decl::Connector(c) if c.operations.iter().any(|op| op.name.name == name) => {
            Some(c)
        }
        _ => None,
    })
}

pub(super) fn find_prompt<'a>(
    file: &'a corvid_ast::File,
    name: &str,
) -> Option<&'a corvid_ast::PromptDecl> {
    file.decls.iter().find_map(|d| match d {
        corvid_ast::Decl::Prompt(p) if p.name.name == name => Some(p),
        _ => None,
    })
}

pub(crate) fn find_agent<'a>(
    file: &'a corvid_ast::File,
    name: &str,
) -> Option<&'a corvid_ast::AgentDecl> {
    file.decls.iter().find_map(|d| match d {
        corvid_ast::Decl::Agent(a) if a.name.name == name => Some(a),
        _ => None,
    })
}
