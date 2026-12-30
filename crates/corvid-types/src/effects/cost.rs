//! Worst-case cost tree analysis.
//!
//! Walks an agent's body in AST shape (as opposed to the typed IR)
//! and builds a `CostTreeNode` tree whose leaves are tool / prompt
//! decl costs and whose interior nodes represent sequencing (sum)
//! or branching (max). Iteration bounds come from `@budget`
//! annotations + statically-bounded for-loops.
//!
//! `render_cost_tree` formats the tree for REPL / diagnostic output.
//!
//! Extracted from `effects.rs` as part of Phase 20i responsibility
//! decomposition.

use super::analyze::{
    find_agent, find_connector_of_operation, find_connector_operation, find_prompt, find_tool,
};
use super::{
    ComposedProfile, CostEstimate, CostNodeKind, CostTreeNode, CostWarning, CostWarningKind,
    EffectRegistry,
};
use corvid_ast::{DimensionValue, Effect, EffectConstraint};
use super::amount::{self, Decimal};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

mod model_calls;
mod program_models;
mod query;
mod render;
pub use model_calls::{
    cost_bound, plan_bound, prompt_calls, CallModel, CostBound, CostPlan, PlanKind, PlanStep, ModelCall, ModelPrice, PromptCalls, Pricing, UnknownKind, UnknownReason,
};
pub use program_models::program_models;
pub use query::{cost_path_for_dimension, numeric_constraint_value};
pub use render::{format_numeric_dimension, render_cost_tree};

// ---- Worst-case cost analysis ----

const COST_DIMENSIONS: [&str; 3] = ["cost", "tokens", "latency_ms"];

/// The most observations a verified provider protocol can make before its
/// declared deadline forces a terminal state (slice 52h-3).
///
/// Deliberately conservative — a budget bound must never UNDER-estimate.
/// A fixed cadence gives `deadline / interval`. An adaptive cadence backs
/// off over time, so its true count is lower; we bound it by the fastest
/// tick the adaptive schedule can produce (1s) rather than modelling the
/// backoff, which over-approximates in the safe direction.
/// The worst-case observation count lives on the declaration itself, so
/// the budget charged here and the bound the counterfactual simulator
/// reports come from one definition and cannot drift apart.
fn worst_case_poll_count(protocol: &corvid_ast::ProviderProtocolDecl) -> u64 {
    protocol.worst_case_poll_count()
}

/// The cost estimate of one call to `prompt`, for a contract that lists
/// the prompt as a callable of its own. `file` declares the prompt, and
/// `imports` are its program's other modules, so a model the prompt names
/// is found with its own `max_tokens:`.
pub fn compute_prompt_cost(
    prompt: &corvid_ast::PromptDecl,
    registry: &EffectRegistry,
    file: &corvid_ast::File,
    imports: Option<&CostImports<'_>>,
) -> CostEstimate {
    let tree = effect_node_for_prompt(prompt, &PromptNames {
        registry,
        local_model_costs: &|_| None,
        model_token_limit: &|model| declared_token_limit(file, imports, model),
        prompt: &|name| find_prompt(file, name),
    });
    CostEstimate { dimensions: tree.costs.clone(), tree, warnings: Vec::new(), bounded: true }
}

pub fn compute_worst_case_cost(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    agent_name: &str,
) -> Option<CostEstimate> {
    let mut analyzer = CostAnalyzer::new(file, resolved, registry);
    analyzer.analyze_agent(agent_name)
}

/// [`compute_worst_case_cost`] with the checker's type of every
/// expression, so a bound can be read from a type: a query loop that
/// ends with `take(search.limit)` runs at most as many times as
/// `limit`'s `between` maximum, because every value of a refined field
/// holds its refinement (B09).
///
/// `imports`, when the file imports other `.cor` modules, lets a call into
/// one be costed there, so `@budget` holds across a project.
pub fn compute_worst_case_cost_with_types(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    agent_name: &str,
    expr_types: &HashMap<corvid_ast::Span, crate::types::Type>,
    methods: &super::MethodCalls,
    imports: Option<&CostImports<'_>>,
) -> Option<CostEstimate> {
    let mut analyzer = CostAnalyzer::new(file, resolved, registry);
    analyzer.expr_types = Some(expr_types);
    analyzer.methods = Some(methods);
    analyzer.imports = imports;
    analyzer.analyze_agent(agent_name)
}

/// What the cost analysis needs to follow a call into another `.cor`
/// module: every loaded module, and the imports of the file being costed.
pub struct CostImports<'a> {
    pub all_modules: &'a HashMap<PathBuf, corvid_resolve::ResolvedModule>,
    pub here: corvid_resolve::ModuleImports,
    pub config: Option<&'a crate::config::CorvidConfig>,
}

impl<'a> CostImports<'a> {
    /// The imports of the root file of `modules`.
    pub fn for_root(
        modules: &'a corvid_resolve::ModuleResolution,
        config: Option<&'a crate::config::CorvidConfig>,
    ) -> Self {
        CostImports { all_modules: &modules.all_modules, here: modules.root_import_map(), config }
    }

    pub(crate) fn module(&self, path: &std::path::Path) -> Option<&'a corvid_resolve::ResolvedModule> {
        self.all_modules.get(path).or_else(|| self.all_modules.values().find(|module| module.path == path))
    }
}

/// A route handler's worst case, by the same analysis as an agent's body,
/// as a tree rooted at a node named `name` (B47 G3a: routes are roots of
/// the agent graph).
pub fn compute_route_cost_with_types(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    registry: &EffectRegistry,
    route: &corvid_ast::HttpRouteDecl,
    name: &str,
    expr_types: &HashMap<corvid_ast::Span, crate::types::Type>,
    methods: &super::MethodCalls,
    imports: Option<&CostImports<'_>>,
) -> CostEstimate {
    let mut analyzer = CostAnalyzer::new(file, resolved, registry);
    analyzer.expr_types = Some(expr_types);
    analyzer.methods = Some(methods);
    analyzer.imports = imports;
    let body = analyzer.analyze_block(&route.body, name);
    CostEstimate {
        dimensions: body.dimensions.clone(),
        tree: CostTreeNode {
            name: name.to_string(),
            kind: CostNodeKind::Agent,
            costs: body.dimensions,
            children: body.tree.children,
            span: route.span,
            dangerous: false,
            file: None,
            model_calls: None,
        },
        warnings: body.warnings,
        bounded: body.bounded,
    }
}

struct CostAnalyzer<'a> {
    file: &'a corvid_ast::File,
    resolved: &'a corvid_resolve::Resolved,
    registry: &'a EffectRegistry,
    /// The checker's type of each expression, when the analysis runs
    /// after checking.
    expr_types: Option<&'a HashMap<corvid_ast::Span, crate::types::Type>>,
    /// What each call written as a method reaches, as the checker resolved
    /// it, when the analysis runs after checking.
    methods: Option<&'a super::MethodCalls>,
    memo: HashMap<String, CostEstimate>,
    visiting: HashSet<String>,
    /// Each refined parameter's `between` bounds, by its local, so a loop
    /// bounded by one is charged at the bound (parameter refinements PR-4).
    param_bounds: HashMap<corvid_resolve::LocalId, (i64, i64)>,
    /// Each length-refined parameter's most items (`docs: List<Doc> where
    /// len_between(1, 100)`), by its local, so a loop or fan-out over one is
    /// charged at that many.
    param_lengths: HashMap<corvid_resolve::LocalId, u64>,
    /// How to follow a call into another `.cor` module, when there are any.
    imports: Option<&'a CostImports<'a>>,
}

impl<'a> CostAnalyzer<'a> {
    fn new(
        file: &'a corvid_ast::File,
        resolved: &'a corvid_resolve::Resolved,
        registry: &'a EffectRegistry,
    ) -> Self {
        Self {
            file,
            resolved,
            registry,
            expr_types: None,
            methods: None,
            memo: HashMap::new(),
            visiting: HashSet::new(),
            param_bounds: refined_param_bounds(file, resolved),
            param_lengths: refined_param_lengths(file, resolved),
            imports: None,
        }
    }

    fn analyze_agent(&mut self, agent_name: &str) -> Option<CostEstimate> {
        if let Some(cached) = self.memo.get(agent_name) {
            return Some(cached.clone());
        }
        let agent = find_agent(self.file, agent_name)?;
        Some(self.analyze_agent_decl(agent_name, agent))
    }

    /// [`Self::analyze_agent`] for an agent already found: one declared
    /// as a method is named `Type.method`, which no agent by name can be.
    fn analyze_agent_decl(&mut self, agent_name: &str, agent: &'a corvid_ast::AgentDecl) -> CostEstimate {
        if let Some(cached) = self.memo.get(agent_name) {
            return cached.clone();
        }
        if !self.visiting.insert(agent_name.to_string()) {
            // A call back into an agent still being costed is recursion,
            // and nothing bounds how deep it goes, so the worst case has
            // no bound. Charging it once would let `@budget` pass a
            // recursive agent that can spend without limit.
            let mut estimate = zero_estimate(agent_name, CostNodeKind::Agent, agent.span);
            estimate.bounded = false;
            estimate.tree.model_calls = Some(PromptCalls::unknown(
                UnknownKind::Recursion,
                agent_name,
                format!("Agent {agent_name} calls itself, and nothing bounds how deep it goes."),
            ));
            return estimate;
        }

        let body_estimate = self.analyze_block(&agent.body, agent_name);
        self.visiting.remove(agent_name);

        let result = CostEstimate {
            dimensions: body_estimate.dimensions.clone(),
            tree: CostTreeNode {
                name: agent_name.to_string(),
                kind: CostNodeKind::Agent,
                costs: body_estimate.dimensions,
                children: body_estimate.tree.children,
                span: agent.span,
                dangerous: false,
                file: None,
                model_calls: None,
            },
            warnings: body_estimate.warnings,
            bounded: body_estimate.bounded,
        };
        self.memo.insert(agent_name.to_string(), result.clone());
        result
    }

    fn analyze_block(&mut self, block: &corvid_ast::Block, agent_name: &str) -> CostEstimate {
        let mut children = Vec::new();
        let mut warnings = Vec::new();
        let mut bounded = true;

        for stmt in &block.stmts {
            let estimate = self.analyze_stmt(stmt, agent_name);
            if !tree_is_zero(&estimate.tree) {
                children.push(estimate.tree);
            }
            warnings.extend(estimate.warnings);
            bounded &= estimate.bounded;
        }

        let tree = sequence_tree("block", CostNodeKind::Sequence, children, block.span);
        CostEstimate {
            dimensions: tree.costs.clone(),
            tree,
            warnings,
            bounded,
        }
    }

    fn analyze_stmt(&mut self, stmt: &corvid_ast::Stmt, agent_name: &str) -> CostEstimate {
        match stmt {
            // Place assignment (45b): the target's index expressions can
            // themselves contain calls, so BOTH sides feed the cost
            // estimate — under-counting the target would let an
            // over-budget call hide inside `xs[classify(t)] = v`.
            corvid_ast::Stmt::Assign {
                target, value, span, ..
            } => {
                let target_est = self.analyze_expr(target, agent_name);
                let value_est = self.analyze_expr(value, agent_name);
                let sequence = sequence_tree(
                    "assign",
                    CostNodeKind::Sequence,
                    vec![
                        wrap_if_needed("target", target_est.tree, target.span()),
                        wrap_if_needed("value", value_est.tree, value.span()),
                    ],
                    *span,
                );
                CostEstimate {
                    dimensions: sequence.costs.clone(),
                    tree: sequence,
                    warnings: collect_warnings(&[target_est.warnings, value_est.warnings]),
                    bounded: target_est.bounded && value_est.bounded,
                }
            }
            corvid_ast::Stmt::Let { value, span, .. }
            | corvid_ast::Stmt::Yield { value, span }
            | corvid_ast::Stmt::Expr { expr: value, span }
            | corvid_ast::Stmt::Approve {
                action: value,
                span,
                ..
            } => {
                let mut estimate = match (stmt, value) {
                    (corvid_ast::Stmt::Approve { .. }, corvid_ast::Expr::Call { args, .. }) => {
                        self.analyze_items(args, agent_name, "approval arguments", *span)
                    }
                    _ => self.analyze_expr(value, agent_name),
                };
                estimate.tree.name = "stmt".into();
                estimate.tree.kind = CostNodeKind::Sequence;
                estimate.tree.costs = estimate.dimensions.clone();
                estimate.tree.children =
                    prune_children(std::mem::take(&mut estimate.tree.children));
                // Where a person decides: after the arguments are worked out,
                // before the program goes on.
                if let corvid_ast::Stmt::Approve { .. } = stmt {
                    let label = match value {
                        corvid_ast::Expr::Call { callee, .. } => match callee.as_ref() {
                            corvid_ast::Expr::Ident { name, .. } => name.name.clone(),
                            _ => "approval".into(),
                        },
                        _ => "approval".into(),
                    };
                    estimate.tree.children.push(zero_estimate(&label, CostNodeKind::Approval, *span).tree);
                }
                estimate.tree = wrap_if_needed("stmt", estimate.tree, *span);
                estimate
            }
            corvid_ast::Stmt::Return {
                value: Some(value),
                span,
                ..
            } => {
                let mut estimate = self.analyze_expr(value, agent_name);
                estimate.tree = wrap_if_needed("return", estimate.tree, *span);
                estimate
            }
            corvid_ast::Stmt::Return { value: None, span, .. } => {
                zero_estimate("return", CostNodeKind::Sequence, *span)
            }
            corvid_ast::Stmt::If {
                cond,
                then_block,
                else_block,
                span,
            } => {
                let cond_est = self.analyze_expr(cond, agent_name);
                let then_est = self.analyze_block(then_block, agent_name);
                let else_est = else_block
                    .as_ref()
                    .map(|block| self.analyze_block(block, agent_name))
                    .unwrap_or_else(|| zero_estimate("else", CostNodeKind::Sequence, *span));
                let branch = branch_tree("if", &then_est.tree, &else_est.tree, *span);
                let sequence = sequence_tree(
                    "if",
                    CostNodeKind::Sequence,
                    vec![
                        wrap_if_needed("condition", cond_est.tree, cond.span()),
                        branch,
                    ],
                    *span,
                );
                CostEstimate {
                    dimensions: sequence.costs.clone(),
                    tree: sequence,
                    warnings: collect_warnings(&[
                        cond_est.warnings,
                        then_est.warnings,
                        else_est.warnings,
                    ]),
                    bounded: cond_est.bounded && then_est.bounded && else_est.bounded,
                }
            }
            // `while` (45k) has no static iteration count by
            // construction: the body + condition feed the tree once
            // and the estimate is UNBOUNDED so `@budget` stays sound.
            // (`for` over a static range stays the bounded-loop tool.)
            // An atomic block runs its body once; its cost is the body's.
            corvid_ast::Stmt::Atomic { body, .. } => self.analyze_block(body, agent_name),
            corvid_ast::Stmt::While { cond, body, span } => {
                let cond_est = self.analyze_expr(cond, agent_name);
                let body_est = self.analyze_block(body, agent_name);
                // A loop that costs nothing however often it runs is not
                // drawn as one with no bound.
                let costs_something = !tree_is_zero(&cond_est.tree) || !tree_is_zero(&body_est.tree);
                let body_tree = if costs_something {
                    unbounded_loop_tree("while", body_est.tree, *span)
                } else {
                    body_est.tree
                };
                let tree = sequence_tree(
                    "while",
                    CostNodeKind::Sequence,
                    vec![wrap_if_needed("cond", cond_est.tree, cond.span()), body_tree],
                    *span,
                );
                let mut warnings = cond_est.warnings;
                warnings.extend(body_est.warnings);
                let zero = !costs_something;
                if !zero {
                    warnings.push(CostWarning {
                        kind: CostWarningKind::UnboundedLoop {
                            agent: agent_name.to_string(),
                            message: format!(
                                "`while` loop at {}..{} — iteration count unknown at compile time",
                                span.start, span.end
                            ),
                        },
                        span: *span,
                    });
                }
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings,
                    // A zero-cost while body cannot spend budget no
                    // matter how many times it runs.
                    bounded: zero,
                }
            }
            corvid_ast::Stmt::Destructure { value, span, .. } => {
                let mut estimate = self.analyze_expr(value, agent_name);
                estimate.tree = wrap_if_needed("destructure", estimate.tree, *span);
                estimate
            }
            // Parallel arms (46e): the $ dimension SUMS across arms
            // (both are paid) — a sequence node composes costs by
            // sum, so `@budget` stays sound; wall-clock parallelism
            // is a latency property, not a cost one.
            corvid_ast::Stmt::Parallel { arms, span } => {
                let mut children = Vec::new();
                let mut warnings = Vec::new();
                let mut bounded = true;
                for arm in arms {
                    let e = self.analyze_expr(&arm.call, agent_name);
                    if !tree_is_zero(&e.tree) {
                        children.push(e.tree);
                    }
                    warnings.extend(e.warnings);
                    bounded &= e.bounded;
                }
                let tree = sequence_tree("parallel", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings,
                    bounded,
                }
            }
            corvid_ast::Stmt::Break { span }
            | corvid_ast::Stmt::Continue { span }
            | corvid_ast::Stmt::Pass { span } => {
                let tree = sequence_tree("flow", CostNodeKind::Sequence, Vec::new(), *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings: Vec::new(),
                    bounded: true,
                }
            }
            corvid_ast::Stmt::For {
                iter, body, span, ..
            } => {
                let iter_est = self.analyze_expr(iter, agent_name);
                if let Some(iterations) = self.static_loop_bound(iter) {
                    let body_est = self.analyze_block(body, agent_name);
                    let loop_tree = scale_tree(body_est.tree.clone(), iterations, *span);
                    let sequence = sequence_tree(
                        "for",
                        CostNodeKind::Sequence,
                        vec![
                            wrap_if_needed("iter", iter_est.tree, iter.span()),
                            loop_tree.clone(),
                        ],
                        *span,
                    );
                    let mut warnings = iter_est.warnings;
                    warnings.extend(body_est.warnings);
                    CostEstimate {
                        dimensions: sequence.costs.clone(),
                        tree: sequence,
                        warnings,
                        bounded: iter_est.bounded && body_est.bounded,
                    }
                } else {
                    let warning = CostWarning {
                        kind: CostWarningKind::UnboundedLoop {
                            agent: agent_name.to_string(),
                            message: format!(
                                "unbounded loop at {}..{} — static iteration count unknown",
                                span.start, span.end
                            ),
                        },
                        span: *span,
                    };
                    // The body stays in the tree, once, under a loop with no
                    // bound: the estimate is unbounded, so `@budget` compares
                    // no number from it, and a reader (`corvid graph`) still
                    // sees what the loop calls.
                    let body_est = self.analyze_block(body, agent_name);
                    let tree = sequence_tree(
                        "for",
                        CostNodeKind::Sequence,
                        vec![
                            wrap_if_needed("iter", iter_est.tree, iter.span()),
                            unbounded_loop_tree("for", body_est.tree, *span),
                        ],
                        *span,
                    );
                    let mut warnings = iter_est.warnings;
                    warnings.extend(body_est.warnings);
                    warnings.push(warning);
                    CostEstimate {
                        dimensions: tree.costs.clone(),
                        tree,
                        warnings,
                        bounded: false,
                    }
                }
            }
        }
    }

    /// The most times a `for` loop over `expr` runs, when that is known
    /// before it runs: the items of a list literal, `range(start, end)`,
    /// or the count a table query ends with (B09), which returns at most
    /// that many rows. A count is a literal (`take(10)`), a refined field
    /// (`take(search.limit)` with `limit: Int where between(1, 50)` gives
    /// 50) or a refined parameter (`range(0, limit)`).
    fn static_loop_bound(&self, expr: &corvid_ast::Expr) -> Option<u64> {
        match expr {
            corvid_ast::Expr::List { items, .. } => Some(items.len() as u64),
            // A parameter whose length is refined holds at most its maximum.
            corvid_ast::Expr::Ident { name, .. } => match self.resolved.bindings.get(&name.span)? {
                corvid_resolve::Binding::Local(local) => self.param_lengths.get(local).copied(),
                _ => None,
            },
            corvid_ast::Expr::Call { callee, args, .. } => {
                // `range(start, end)` runs `end - start` times: at most the
                // largest end less the smallest start.
                if let (corvid_ast::Expr::Ident { name, .. }, [start, end]) = (callee.as_ref(), args.as_slice()) {
                    if matches!(self.resolved.bindings.get(&name.span), Some(corvid_resolve::Binding::BuiltIn(corvid_resolve::BuiltIn::Range))) {
                        let (_, end_max) = self.int_bounds(end)?;
                        let (start_min, _) = self.int_bounds(start)?;
                        return Some(u64::try_from(end_max.saturating_sub(start_min)).unwrap_or(0));
                    }
                }
                let query = crate::table_ops::table_query_call(callee, args, self.file, &self.resolved.symbols, &self.resolved.bindings)?;
                let (_, max) = self.int_bounds(query.take?)?;
                Some(u64::try_from(max).unwrap_or(0))
            }
            _ => None,
        }
    }

    /// The least and greatest value an `Int` expression can have, when
    /// that is known before the program runs: a literal, a refined
    /// parameter, or a refined field (every value of one holds its
    /// refinement).
    fn int_bounds(&self, expr: &corvid_ast::Expr) -> Option<(i64, i64)> {
        match expr {
            corvid_ast::Expr::Literal { value: corvid_ast::Literal::Int(n), .. } => Some((*n, *n)),
            corvid_ast::Expr::Ident { name, .. } => match self.resolved.bindings.get(&name.span)? {
                corvid_resolve::Binding::Local(local) => self.param_bounds.get(local).copied(),
                _ => None,
            },
            corvid_ast::Expr::FieldAccess { target, field, .. } => self.refined_bounds(target, &field.name),
            _ => None,
        }
    }

    /// The `between` bounds of `target.field`, read from the record type
    /// the checker gave `target`. A negative maximum bounds the rows at
    /// zero, since `take` of a negative count stops the run.
    fn refined_bounds(&self, target: &corvid_ast::Expr, field: &str) -> Option<(i64, i64)> {
        let crate::types::Type::Struct(id) = self.expr_types?.get(&target.span())?.bare() else {
            return None;
        };
        let span = self.resolved.symbols.get(*id).span;
        let fields = self.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Type(t) if t.span == span => Some(t.fields.as_slice()),
            corvid_ast::Decl::Table(table) if table.record.span == span => Some(table.record.fields.as_slice()),
            _ => None,
        })?;
        fields.iter().find(|f| f.name.name == field)?.refinement.as_ref()?.int_bounds()
    }

    fn analyze_expr(&mut self, expr: &corvid_ast::Expr, agent_name: &str) -> CostEstimate {
        match expr {
            corvid_ast::Expr::Call { callee, args, span } => {
                let mut children = Vec::new();
                let callee_est = self.analyze_expr(callee, agent_name);
                if !tree_is_zero(&callee_est.tree) {
                    children.push(callee_est.tree);
                }
                let mut warnings = callee_est.warnings;
                let mut bounded = callee_est.bounded;
                for arg in args {
                    let arg_est = self.analyze_expr(arg, agent_name);
                    if !tree_is_zero(&arg_est.tree) {
                        children.push(arg_est.tree);
                    }
                    warnings.extend(arg_est.warnings);
                    bounded &= arg_est.bounded;
                }
                if let Some((call_tree, callee_bounded)) = self.call_cost_tree(callee, agent_name, *span) {
                    // A callee whose worst case has no bound leaves its
                    // caller with none: its numbers are one pass.
                    if !callee_bounded {
                        bounded = false;
                        warnings.push(CostWarning {
                            kind: CostWarningKind::UnboundedLoop {
                                agent: agent_name.to_string(),
                                message: format!(
                                    "calls `{}` at {}..{}, whose worst case has no bound",
                                    call_tree.name, span.start, span.end
                                ),
                            },
                            span: *span,
                        });
                    }
                    children.push(call_tree);
                }
                if let Some((table, operation)) = self.table_operation(callee, args) {
                    // A query chain is one statement: its inner stages
                    // (`Card.where(...)` under `.order_by(...)`) are not
                    // operations of their own.
                    for child in &mut children {
                        drop_table_nodes(child);
                    }
                    children.push(CostTreeNode {
                        name: table.to_string(),
                        kind: CostNodeKind::Table { operation },
                        costs: zero_costs(),
                        children: Vec::new(),
                        span: *span,
                        dangerous: false,
                        file: None,
                        model_calls: None,
                    });
                }
                let tree = sequence_tree("call", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings,
                    bounded,
                }
            }
            corvid_ast::Expr::FieldAccess { target, .. } => self.analyze_expr(target, agent_name),
            corvid_ast::Expr::Index {
                target,
                index,
                span,
            } => {
                let target_est = self.analyze_expr(target, agent_name);
                let index_est = self.analyze_expr(index, agent_name);
                let tree = sequence_tree(
                    "index",
                    CostNodeKind::Sequence,
                    vec![target_est.tree, index_est.tree],
                    *span,
                );
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings: collect_warnings(&[target_est.warnings, index_est.warnings]),
                    bounded: target_est.bounded && index_est.bounded,
                }
            }
            corvid_ast::Expr::BinOp {
                left, right, span, ..
            } => {
                let left_est = self.analyze_expr(left, agent_name);
                let right_est = self.analyze_expr(right, agent_name);
                let tree = sequence_tree(
                    "binop",
                    CostNodeKind::Sequence,
                    vec![left_est.tree, right_est.tree],
                    *span,
                );
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings: collect_warnings(&[left_est.warnings, right_est.warnings]),
                    bounded: left_est.bounded && right_est.bounded,
                }
            }
            corvid_ast::Expr::UnOp { operand, span, .. } => {
                let estimate = self.analyze_expr(operand, agent_name);
                let tree = wrap_if_needed("unop", estimate.tree, *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings: estimate.warnings,
                    bounded: estimate.bounded,
                }
            }
            corvid_ast::Expr::Match {
                scrutinee,
                arms,
                span,
                ..
            } => {
                // Conservative over-approximation: cost = scrutinee +
                // every arm (guards + bodies). Keeps @budget sound
                // without per-branch max machinery; tighten later if
                // real programs need it.
                let mut children = Vec::new();
                let mut warnings = Vec::new();
                let mut bounded = true;
                let s_est = self.analyze_expr(scrutinee, agent_name);
                if !tree_is_zero(&s_est.tree) {
                    children.push(s_est.tree);
                }
                warnings.extend(s_est.warnings);
                bounded &= s_est.bounded;
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        let e = self.analyze_expr(g, agent_name);
                        if !tree_is_zero(&e.tree) {
                            children.push(e.tree);
                        }
                        warnings.extend(e.warnings);
                        bounded &= e.bounded;
                    }
                    let e = self.analyze_expr(&arm.body, agent_name);
                    if !tree_is_zero(&e.tree) {
                        children.push(e.tree);
                    }
                    warnings.extend(e.warnings);
                    bounded &= e.bounded;
                }
                let sequence = sequence_tree("match", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: sequence.costs.clone(),
                    tree: sequence,
                    warnings,
                    bounded,
                }
            }
            corvid_ast::Expr::StructLiteral {
                fields,
                spread,
                span,
                ..
            } => {
                let mut children = Vec::new();
                let mut warnings = Vec::new();
                let mut bounded = true;
                for f in fields {
                    if let Some(v) = &f.value {
                        let e = self.analyze_expr(v, agent_name);
                        if !tree_is_zero(&e.tree) {
                            children.push(e.tree);
                        }
                        warnings.extend(e.warnings);
                        bounded &= e.bounded;
                    }
                }
                if let Some(s) = spread {
                    let e = self.analyze_expr(s, agent_name);
                    if !tree_is_zero(&e.tree) {
                        children.push(e.tree);
                    }
                    warnings.extend(e.warnings);
                    bounded &= e.bounded;
                }
                let tree = sequence_tree("struct_literal", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings,
                    bounded,
                }
            }
            // A fan-out runs its body once per item, as a `for` loop does, so
            // it is costed as one: scaled by the list's static bound, and
            // unbounded without one, so `@budget` stays sound. Running items
            // at once changes when the cost is spent, not how much.
            corvid_ast::Expr::ParallelFor { iterable, limit, body, span, .. } => {
                let iter_est = self.analyze_expr(iterable, agent_name);
                let limit_est = self.analyze_expr(limit, agent_name);
                let body_est = self.analyze_expr(body, agent_name);
                let mut warnings = iter_est.warnings;
                warnings.extend(limit_est.warnings);
                warnings.extend(body_est.warnings);
                let (items, bounded) = match self.static_loop_bound(iterable) {
                    Some(iterations) => (scale_tree(body_est.tree, iterations, *span), iter_est.bounded && body_est.bounded),
                    None => {
                        warnings.push(CostWarning {
                            kind: CostWarningKind::UnboundedLoop {
                                agent: agent_name.to_string(),
                                message: format!(
                                    "fan-out at {}..{}: the number of items is not known statically; \
                                     run it over a list literal, `range(...)` with bounded ends, or a query ending in `.take(N)`",
                                    span.start, span.end
                                ),
                            },
                            span: *span,
                        });
                        (unbounded_loop_tree("parallel for", body_est.tree, *span), false)
                    }
                };
                let tree = sequence_tree(
                    "parallel for",
                    CostNodeKind::Sequence,
                    vec![wrap_if_needed("iter", iter_est.tree, iterable.span()), items],
                    *span,
                );
                CostEstimate { dimensions: tree.costs.clone(), tree, warnings, bounded }
            }
            corvid_ast::Expr::Lambda { body, span, .. } => {
                // A lambda's body runs once per CALL, and the call
                // count is statically unknown at the creation site.
                // A body with zero static cost keeps the lambda
                // free; any nonzero cost makes the estimate
                // unbounded (the same rule as a loop without a
                // static iteration count) so `@budget` stays sound.
                let body_est = self.analyze_expr(body, agent_name);
                if tree_is_zero(&body_est.tree) && body_est.bounded {
                    let tree =
                        sequence_tree("lambda", CostNodeKind::Sequence, Vec::new(), *span);
                    CostEstimate {
                        dimensions: tree.costs.clone(),
                        tree,
                        warnings: body_est.warnings,
                        bounded: true,
                    }
                } else {
                    let warning = CostWarning {
                        kind: CostWarningKind::UnboundedLoop {
                            agent: agent_name.to_string(),
                            message: format!(
                                "lambda with effectful body at {}..{} — static call count unknown",
                                span.start, span.end
                            ),
                        },
                        span: *span,
                    };
                    let tree = unbounded_loop_tree("lambda", body_est.tree, *span);
                    let mut warnings = body_est.warnings;
                    warnings.push(warning);
                    CostEstimate {
                        dimensions: tree.costs.clone(),
                        tree,
                        warnings,
                        bounded: false,
                    }
                }
            }
            corvid_ast::Expr::MapLiteral { entries, span } => {
                let mut children = Vec::new();
                let mut warnings = Vec::new();
                let mut bounded = true;
                for (k, v) in entries {
                    for e in [k, v] {
                        let estimate = self.analyze_expr(e, agent_name);
                        if !tree_is_zero(&estimate.tree) {
                            children.push(estimate.tree);
                        }
                        warnings.extend(estimate.warnings);
                        bounded &= estimate.bounded;
                    }
                }
                let sequence =
                    sequence_tree("map", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: sequence.costs.clone(),
                    tree: sequence,
                    warnings,
                    bounded,
                }
            }
            corvid_ast::Expr::List { items, span } => self.analyze_items(items, agent_name, "list", *span),
            corvid_ast::Expr::TryPropagate { inner, .. } => self.analyze_expr(inner, agent_name),
            corvid_ast::Expr::TrustBoundary { inner, .. } => self.analyze_expr(inner, agent_name),
            corvid_ast::Expr::TryRetry { body, attempts, fallback, span, .. } => {
                // The worst case: every attempt runs and fails, then the
                // fallback runs. Each attempt can spend the body's cost,
                // so `retry 3 times` is charged three times it.
                let estimate = self.analyze_expr(body, agent_name);
                let mut warnings = estimate.warnings;
                let mut bounded = estimate.bounded;
                let mut children = vec![scale_tree(estimate.tree, (*attempts).max(1), *span)];
                if let Some(fallback) = fallback {
                    let fallback = self.analyze_expr(fallback, agent_name);
                    warnings.extend(fallback.warnings);
                    bounded &= fallback.bounded;
                    children.push(fallback.tree);
                }
                let tree = sequence_tree("retry", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings,
                    bounded,
                }
            }
            corvid_ast::Expr::Replay {
                trace,
                arms,
                else_body,
                span,
            } => {
                // Cost accounting for `replay` blocks: replay reads a
                // recorded trace and substitutes its values — the
                // block itself issues no live LLM / tool calls. Cost
                // for replay is therefore the cost of whichever arm
                // body ends up executing, approximated as the max
                // across arms. Subexpression costs are still
                // analyzed so e.g. an arm body calling a priced
                // tool shows up in the estimate.
                //
                // Exact arm-selection + pattern cost-typing lands
                // with 21-inv-E-3; until then we take the union
                // (sequence) of every arm's estimate as a
                // conservative upper bound.
                let mut children = Vec::new();
                let mut warnings = Vec::new();
                let mut bounded = true;
                let trace_est = self.analyze_expr(trace, agent_name);
                if !tree_is_zero(&trace_est.tree) {
                    children.push(trace_est.tree);
                }
                warnings.extend(trace_est.warnings);
                bounded &= trace_est.bounded;
                for arm in arms {
                    let arm_est = self.analyze_expr(&arm.body, agent_name);
                    if !tree_is_zero(&arm_est.tree) {
                        children.push(arm_est.tree);
                    }
                    warnings.extend(arm_est.warnings);
                    bounded &= arm_est.bounded;
                }
                let else_est = self.analyze_expr(else_body, agent_name);
                if !tree_is_zero(&else_est.tree) {
                    children.push(else_est.tree);
                }
                warnings.extend(else_est.warnings);
                bounded &= else_est.bounded;
                let tree = sequence_tree("replay", CostNodeKind::Sequence, children, *span);
                CostEstimate {
                    dimensions: tree.costs.clone(),
                    tree,
                    warnings,
                    bounded,
                }
            }
            corvid_ast::Expr::Literal { .. } | corvid_ast::Expr::Ident { .. } => {
                zero_estimate("expr", CostNodeKind::Sequence, expr.span())
            }
        }
    }

    fn analyze_items(&mut self, items: &[corvid_ast::Expr], agent_name: &str, label: &str, span: corvid_ast::Span) -> CostEstimate {
        let mut children = Vec::new();
        let mut warnings = Vec::new();
        let mut bounded = true;
        for item in items {
            let estimate = self.analyze_expr(item, agent_name);
            if !tree_is_zero(&estimate.tree) {
                children.push(estimate.tree);
            }
            warnings.extend(estimate.warnings);
            bounded &= estimate.bounded;
        }
        let tree = sequence_tree(label, CostNodeKind::Sequence, children, span);
        CostEstimate {
            dimensions: tree.costs.clone(),
            tree,
            warnings,
            bounded,
        }
    }

    /// The table and operation a call is, by the recognizers the checker
    /// and the lowerer use: a write, or a whole query chain.
    fn table_operation(
        &self,
        callee: &corvid_ast::Expr,
        args: &[corvid_ast::Expr],
    ) -> Option<(&'a str, &'static str)> {
        if let Some((table, op)) =
            crate::table_ops::table_call_target(callee, self.file, &self.resolved.symbols, &self.resolved.bindings)
        {
            return Some((table.record.name.name.as_str(), op.name()));
        }
        let query =
            crate::table_ops::table_query_call(callee, args, self.file, &self.resolved.symbols, &self.resolved.bindings)?;
        let operation = query.aggregate.map_or("query", |(aggregate, _)| aggregate.name());
        Some((query.table.record.name.name.as_str(), operation))
    }

    fn call_cost_tree(
        &mut self,
        callee: &corvid_ast::Expr,
        agent_name: &str,
        span: corvid_ast::Span,
    ) -> Option<(CostTreeNode, bool)> {
        // What calling `callee` costs, and whether that worst case is
        // bounded: a tool or prompt always is; an agent is when its body is.
        let bounded = |node: CostTreeNode| (node, true);
        if let Some((import, function)) = super::python_call_target(
            callee, self.file, &self.resolved.symbols, &self.resolved.bindings,
        ) {
            return Some(bounded(effect_node_for_decl(
                &format!("{}.{}", import.module, function.name.name),
                CostNodeKind::Tool,
                &import.effect_row,
                Effect::Safe,
                self.registry,
                span,
            )));
        }
        if let Some(model) = self.model_call(callee, span) {
            return Some(bounded(model));
        }
        if let Some(imported) = self.imported_call(callee, span) {
            return imported;
        }
        // `account.drain()`: the method the checker resolved costs what
        // the same declaration called by name does.
        if let Some(def_id) = self.methods.and_then(|methods| super::method_call_target(callee, methods)) {
            return self.method_cost_tree(def_id, span);
        }
        let corvid_ast::Expr::Ident { name, .. } = callee else {
            return None;
        };
        let binding = self.resolved.bindings.get(&name.span)?;
        let corvid_resolve::Binding::Decl(def_id) = binding else {
            return None;
        };
        let entry = self.resolved.symbols.get(*def_id);
        let (entry_name, entry_kind) = (entry.name.clone(), entry.kind);
        let _ = agent_name;
        self.decl_cost_tree(&entry_name, entry_kind, span)
    }

    /// What calling the method `def_id` costs, and whether that worst case
    /// is bounded: as [`Self::decl_cost_tree`] costs a declaration called by
    /// name, with the method named `Type.method`.
    fn method_cost_tree(&mut self, def_id: corvid_resolve::DefId, span: corvid_ast::Span) -> Option<(CostTreeNode, bool)> {
        let method = super::method_decl(self.file, self.resolved, def_id)?;
        let label = method.label();
        if let Some(tool) = method.tool() {
            return Some((
                effect_node_for_decl(&label, CostNodeKind::Tool, &tool.effect_row, tool.effect, self.registry, span),
                true,
            ));
        }
        if let Some(prompt) = method.prompt() {
            let mut node = self.prompt_node(prompt);
            node.name = label;
            node.span = span;
            return Some((node, true));
        }
        let agent = method.agent()?;
        let estimate = self.analyze_agent_decl(&label, agent);
        let mut node = rename_tree(estimate.tree, &label);
        node.span = span;
        Some((node, estimate.bounded))
    }

    /// What calling the declaration `name` of this file costs, and whether
    /// that worst case is bounded.
    fn decl_cost_tree(
        &mut self,
        name: &str,
        kind: corvid_resolve::DeclKind,
        span: corvid_ast::Span,
    ) -> Option<(CostTreeNode, bool)> {
        let bounded = |node: CostTreeNode| (node, true);
        match kind {
            corvid_resolve::DeclKind::Tool => {
                if let Some(tool) = find_tool(self.file, name) {
                    return Some(bounded(effect_node_for_decl(
                        &tool.name.name,
                        CostNodeKind::Tool,
                        &tool.effect_row,
                        tool.effect,
                        self.registry,
                        span,
                    )));
                }
                // A connector `operation` also resolves as a Tool but
                // lives inside `Decl::Connector` (slice 52g-3a), so
                // `find_tool` misses it. Costing it here is what keeps
                // `@budget` sound for connector-using programs.
                let op = find_connector_operation(self.file, name)?;
                let node = effect_node_for_decl(
                    &op.name.name,
                    CostNodeKind::Tool,
                    &op.effect_row,
                    op.effect,
                    self.registry,
                    span,
                );
                // What the budget must cover is the number of REQUESTS the
                // worst case actually sends, which is two independent
                // multipliers.
                //
                // A verified provider protocol does not make one request:
                // it submits and then polls until a terminal state or the
                // declared deadline, and that worst case is knowable
                // statically from the declaration.
                //
                // Every one of those requests can also be retried. `retry:
                // N` was previously absent from this calculation entirely,
                // so a connector declaring `retry: 3` was charged a
                // quarter of what it could spend — the same class of hole
                // as the dropped connector cost node, in the same
                // analysis.
                let polls = match &op.protocol {
                    Some(protocol) => 1 + worst_case_poll_count(protocol),
                    None => 1,
                };
                let attempts = find_connector_of_operation(self.file, name)
                    .and_then(|c| c.retry)
                    .unwrap_or(0)
                    + 1;
                let requests = polls.saturating_mul(attempts);
                if requests > 1 {
                    Some(bounded(scale_tree(node, requests, span)))
                } else {
                    Some(bounded(node))
                }
            }
            corvid_resolve::DeclKind::Prompt => {
                let prompt = find_prompt(self.file, name)?;
                // A step is located where it is called, as tool steps are.
                let mut node = self.prompt_node(prompt);
                node.span = span;
                Some(bounded(node))
            }
            corvid_resolve::DeclKind::Agent => self.analyze_agent(name).map(|estimate| {
                let mut node = rename_tree(estimate.tree, name);
                node.span = span;
                (node, estimate.bounded)
            }),
            _ => None,
        }
    }

    /// A call to an imported model file (B51), or an operation on an
    /// imported tokenizer: it costs what its import's
    /// `effects:` declare, as a Python import's call does, so `@budget`
    /// covers local inference.
    fn model_call(&self, callee: &corvid_ast::Expr, span: corvid_ast::Span) -> Option<CostTreeNode> {
        // `scorer(...)`, or a tokenizer's `tok.count(...)`.
        let name = match callee {
            corvid_ast::Expr::Ident { name, .. } => name,
            corvid_ast::Expr::FieldAccess { target, .. } => match target.as_ref() {
                corvid_ast::Expr::Ident { name, .. } => name,
                _ => return None,
            },
            _ => return None,
        };
        let Some(corvid_resolve::Binding::Decl(id)) = self.resolved.bindings.get(&name.span) else { return None };
        let entry = self.resolved.symbols.get(*id);
        // `text_small.embed(text)` (embeddings E1) or `scribe.transcribe(audio)`
        // (AI breadth B1): charged the effects the model names, which the
        // checker requires of a model called so.
        if let (corvid_resolve::DeclKind::Model, corvid_ast::Expr::FieldAccess { field: method, .. }) = (entry.kind, callee) {
            let model = self.file.decls.iter().find_map(|decl| match decl {
                corvid_ast::Decl::Model(model) if model.span == entry.span => Some(model),
                _ => None,
            })?;
            let effects: Vec<corvid_ast::EffectRef> = model
                .fields
                .iter()
                .filter(|field| field.name.name == "effects")
                .filter_map(|field| match &field.value {
                    corvid_ast::DimensionValue::Name(effect) => {
                        Some(corvid_ast::EffectRef { name: corvid_ast::Ident::new(effect.clone(), field.span), span: field.span })
                    }
                    _ => None,
                })
                .collect();
            let row = corvid_ast::EffectRow { effects, span };
            return Some(effect_node_for_decl(&format!("{}.{}", name.name, method.name), CostNodeKind::Tool, &row, Effect::Safe, self.registry, span));
        }
        if entry.kind != corvid_resolve::DeclKind::Import {
            return None;
        }
        let import = self.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Import(import)
                if import.span == entry.span && import.source == corvid_ast::ImportSource::Model =>
            {
                Some(import)
            }
            _ => None,
        })?;
        Some(effect_node_for_decl(&name.name, CostNodeKind::Tool, &import.effect_row, Effect::Safe, self.registry, span))
    }

    /// What one call to `prompt`, which this file declares, costs.
    fn prompt_node(&self, prompt: &corvid_ast::PromptDecl) -> CostTreeNode {
        effect_node_for_prompt(prompt, &PromptNames {
            registry: self.registry,
            local_model_costs: &|model| self.local_model_costs(model),
            model_token_limit: &|model| declared_token_limit(self.file, self.imports, model),
            prompt: &|name| find_prompt(self.file, name),
        })
    }

    /// What one call to the model a prompt routes to, by `name`, costs when
    /// it is a model file the program imports (B51 N3): its import's
    /// `effects:`. `None` for a declared model, whose cost the prompt's own
    /// effects carry.
    fn local_model_costs(&self, name: &str) -> Option<HashMap<String, Decimal>> {
        let import = self.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Import(import)
                if import.source == corvid_ast::ImportSource::Model
                    && import.alias.as_ref().is_some_and(|alias| alias.name == name) =>
            {
                Some(import)
            }
            _ => None,
        })?;
        let effects: Vec<&str> = import.effect_row.effects.iter().map(|effect| effect.name.name.as_str()).collect();
        Some(numeric_dimensions_from_profile(&self.registry.compose(&effects)))
    }

    /// A call into another `.cor` module, through a name a `use` lifted or
    /// `alias.name`: costed in that module, with its own effects and
    /// imports, so a budget is charged what the callee can spend there.
    /// `None` when the callee is not imported; `Some(None)` when it is
    /// but costs nothing (a type or a pure function).
    fn imported_call(
        &mut self,
        callee: &corvid_ast::Expr,
        span: corvid_ast::Span,
    ) -> Option<Option<(CostTreeNode, bool)>> {
        let symbols = &self.resolved.symbols;
        let bindings = &self.resolved.bindings;
        let decl_of = |ident: &corvid_ast::Ident| match bindings.get(&ident.span) {
            Some(corvid_resolve::Binding::Decl(id)) => Some(symbols.get(*id)),
            _ => None,
        };
        let (label, target) = match callee {
            corvid_ast::Expr::Ident { name, .. } => {
                let entry = decl_of(name)?;
                if entry.kind != corvid_resolve::DeclKind::ImportedUse {
                    return None;
                }
                let target = self.imports.and_then(|imports| {
                    let used = imports.here.uses.get(&entry.name)?;
                    Some((imports.module(&used.module_path)?, used.export.name.clone(), used.export.kind))
                });
                (name.name.clone(), target)
            }
            corvid_ast::Expr::FieldAccess { target, field, .. } => {
                let corvid_ast::Expr::Ident { name: alias, .. } = target.as_ref() else { return None };
                let entry = decl_of(alias)?;
                if entry.kind != corvid_resolve::DeclKind::Import {
                    return None;
                }
                // A Python import is costed by `python_call_target`.
                let corvid_import = self.file.decls.iter().any(|decl| {
                    matches!(decl, corvid_ast::Decl::Import(import)
                        if import.span == entry.span && import.source != corvid_ast::ImportSource::Python)
                });
                if !corvid_import {
                    return None;
                }
                let target = self.imports.and_then(|imports| {
                    let module = imports.module(imports.here.aliases.get(&alias.name)?)?;
                    let export = module.exports.get(&field.name)?;
                    Some((module, export.name.clone(), export.kind))
                });
                (format!("{}.{}", alias.name, field.name), target)
            }
            _ => return None,
        };
        let Some((module, name, kind)) = target else {
            // The module did not load, so what the call can cost is
            // unknown: it is never charged as free.
            let mut node = zero_estimate(&label, CostNodeKind::Tool, span).tree;
            node.model_calls = Some(PromptCalls::unknown(
                UnknownKind::ModuleNotLoaded,
                &label,
                format!("The call to {label} is into a module that was not loaded here, so what it costs is not known."),
            ));
            return Some(Some((node, false)));
        };
        if !matches!(
            kind,
            corvid_resolve::DeclKind::Tool | corvid_resolve::DeclKind::Prompt | corvid_resolve::DeclKind::Agent
        ) {
            return Some(None);
        }
        let imports = self.imports?;
        let registry = crate::checker::module_effect_registry(module, imports.all_modules, imports.config);
        let module_imports =
            CostImports { all_modules: imports.all_modules, here: module.imports.clone(), config: imports.config };
        let mut there = CostAnalyzer::new(&module.file, &module.resolved, &registry);
        there.imports = Some(&module_imports);
        // Its method calls, as the module's own check resolved them.
        there.methods = Some(super::module_method_calls(module));
        let (mut node, bounded) = there.decl_cost_tree(&name, kind, span)?;
        // The call is in this file; the steps under it are in the module.
        let path = module.path.to_string_lossy().into_owned();
        for child in &mut node.children {
            set_file(child, &path);
        }
        Some(Some((node, bounded)))
    }
}

/// Mark `node` and the steps under it as in the module at `path`, where
/// a deeper call has not already named its own.
fn set_file(node: &mut CostTreeNode, path: &str) {
    if node.file.is_none() {
        node.file = Some(path.to_string());
    }
    for child in &mut node.children {
        set_file(child, path);
    }
}

fn zero_estimate(name: &str, kind: CostNodeKind, span: corvid_ast::Span) -> CostEstimate {
    let costs = zero_costs();
    CostEstimate {
        dimensions: costs.clone(),
        tree: CostTreeNode {
            name: name.to_string(),
            kind,
            costs,
            children: Vec::new(),
            span,
            dangerous: false,
            file: None,
            model_calls: None,
        },
        warnings: Vec::new(),
        bounded: true,
    }
}

fn zero_costs() -> HashMap<String, Decimal> {
    COST_DIMENSIONS
        .iter()
        .map(|dim| ((*dim).to_string(), Decimal::ZERO))
        .collect()
}

fn sequence_tree(
    name: &str,
    kind: CostNodeKind,
    children: Vec<CostTreeNode>,
    span: corvid_ast::Span,
) -> CostTreeNode {
    let children = prune_children(children);
    let mut costs = zero_costs();
    for child in &children {
        add_costs(&mut costs, &child.costs);
    }
    CostTreeNode {
        name: name.to_string(),
        kind,
        costs,
        children,
        span,
        dangerous: false,
        file: None,
        model_calls: None,
    }
}

fn branch_tree(
    name: &str,
    then_tree: &CostTreeNode,
    else_tree: &CostTreeNode,
    span: corvid_ast::Span,
) -> CostTreeNode {
    let mut costs = zero_costs();
    for dim in COST_DIMENSIONS {
        let then_cost = then_tree.costs.get(dim).copied().unwrap_or(Decimal::ZERO);
        let else_cost = else_tree.costs.get(dim).copied().unwrap_or(Decimal::ZERO);
        costs.insert(dim.to_string(), then_cost.max(else_cost));
    }
    CostTreeNode {
        name: name.to_string(),
        kind: CostNodeKind::Branch,
        costs,
        children: prune_children(vec![then_tree.clone(), else_tree.clone()]),
        span,
        dangerous: false,
        file: None,
        model_calls: None,
    }
}

fn wrap_if_needed(name: &str, tree: CostTreeNode, span: corvid_ast::Span) -> CostTreeNode {
    if tree.name == name && matches!(tree.kind, CostNodeKind::Sequence) {
        tree
    } else {
        sequence_tree(name, CostNodeKind::Sequence, vec![tree], span)
    }
}

/// A step with nothing in it: no cost and no children. Only grouping
/// nodes are dropped this way; a call or an approval stays even when it
/// costs nothing, because it is a step the program takes and the agent
/// graph shows it.
fn tree_is_zero(tree: &CostTreeNode) -> bool {
    matches!(tree.kind, CostNodeKind::Sequence | CostNodeKind::Condition)
        && tree.costs.values().all(|value| *value <= Decimal::ZERO)
        && tree.children.is_empty()
}

fn prune_children(children: Vec<CostTreeNode>) -> Vec<CostTreeNode> {
    children
        .into_iter()
        .filter(|child| !tree_is_zero(child))
        .collect()
}

fn add_costs(target: &mut HashMap<String, Decimal>, source: &HashMap<String, Decimal>) {
    for dim in COST_DIMENSIONS {
        let next = amount::add(
            target.get(dim).copied().unwrap_or(Decimal::ZERO),
            source.get(dim).copied().unwrap_or(Decimal::ZERO),
        );
        target.insert(dim.to_string(), next);
    }
}

/// Remove the table-operation nodes under `node`: they are stages of a
/// query chain an enclosing call stands for.
fn drop_table_nodes(node: &mut CostTreeNode) {
    node.children.retain(|child| !matches!(child.kind, CostNodeKind::Table { .. }));
    for child in &mut node.children {
        drop_table_nodes(child);
    }
}

/// A body that runs a number of times nothing bounds: a loop node with no
/// iteration count, costing one pass. The estimate holding it is
/// unbounded, so the budget check compares none of its numbers.
fn unbounded_loop_tree(name: &str, body: CostTreeNode, span: corvid_ast::Span) -> CostTreeNode {
    CostTreeNode {
        name: name.to_string(),
        kind: CostNodeKind::Loop { iterations: None },
        costs: body.costs.clone(),
        children: vec![body],
        span,
        dangerous: false,
        file: None,
        model_calls: None,
    }
}

fn scale_tree(tree: CostTreeNode, iterations: u64, span: corvid_ast::Span) -> CostTreeNode {
    let name = tree.name.clone();
    let costs = tree
        .costs
        .iter()
        .map(|(dim, value)| (dim.clone(), amount::times(*value, iterations)))
        .collect();
    CostTreeNode {
        name,
        kind: CostNodeKind::Loop {
            iterations: Some(iterations),
        },
        costs,
        children: vec![tree],
        span,
        dangerous: false,
        file: None,
        model_calls: None,
    }
}

fn collect_warnings(chunks: &[Vec<CostWarning>]) -> Vec<CostWarning> {
    let mut warnings = Vec::new();
    for chunk in chunks {
        warnings.extend(chunk.clone());
    }
    warnings
}


fn effect_node_for_decl(
    name: &str,
    kind: CostNodeKind,
    effect_row: &corvid_ast::EffectRow,
    legacy_effect: Effect,
    registry: &EffectRegistry,
    span: corvid_ast::Span,
) -> CostTreeNode {
    let mut effect_names: Vec<&str> = effect_row
        .effects
        .iter()
        .map(|effect| effect.name.name.as_str())
        .collect();
    if matches!(legacy_effect, Effect::Dangerous) {
        effect_names.push("dangerous");
    }
    let profile = registry.compose(&effect_names);
    CostTreeNode {
        name: name.to_string(),
        kind,
        costs: numeric_dimensions_from_profile(&profile),
        children: Vec::new(),
        span,
        dangerous: matches!(legacy_effect, Effect::Dangerous),
        file: None,
        model_calls: None,
    }
}

/// The `max_tokens:` of the model the program declares under `name`
/// ([`program_models`]). `None` when it declares none of that name, or the
/// model gives no limit.
fn declared_token_limit(file: &corvid_ast::File, imports: Option<&CostImports<'_>>, name: &str) -> Option<u64> {
    program_models::program_model(file, imports, name).and_then(corvid_ast::declared_max_tokens)
}

/// What a prompt's names mean where it is declared.
struct PromptNames<'n, 'f> {
    registry: &'n EffectRegistry,
    /// What a call to an imported model file costs, by its import's effects.
    local_model_costs: &'n dyn Fn(&str) -> Option<HashMap<String, Decimal>>,
    /// A declared model's own `max_tokens:`.
    model_token_limit: &'n dyn Fn(&str) -> Option<u64>,
    /// The prompt an `adversarial` stage names.
    prompt: &'n dyn Fn(&str) -> Option<&'f corvid_ast::PromptDecl>,
}

fn effect_node_for_prompt(prompt: &corvid_ast::PromptDecl, names: &PromptNames<'_, '_>) -> CostTreeNode {
    prompt_node_within(prompt, names, &mut Vec::new())
}

/// [`effect_node_for_prompt`], inside the `adversarial` checks named in
/// `within`, so a check that is a stage of itself is said to have no bound.
fn prompt_node_within(prompt: &corvid_ast::PromptDecl, names: &PromptNames<'_, '_>, within: &mut Vec<String>) -> CostTreeNode {
    let PromptNames { registry, local_model_costs, model_token_limit, .. } = names;
    let effect_names: Vec<&str> = prompt
        .effect_row
        .effects
        .iter()
        .map(|effect| effect.name.name.as_str())
        .collect();
    let profile = registry.compose(&effect_names);
    let mut costs = numeric_dimensions_from_profile(&profile);
    // A model file the prompt routes to (B51 N3) costs what its import
    // declares on each call. The worst case is the dearest one it can
    // reach; the multipliers below then count the calls.
    for (dimension, value) in dearest_local_model(prompt, local_model_costs) {
        let slot = costs.entry(dimension).or_insert(Decimal::ZERO);
        *slot = amount::add(*slot, value);
    }
    if prompt.params.iter().any(|p| matches!(p.ty, corvid_ast::TypeRef::Function { .. })) {
        // Each tool call can require another provider turn before the final response.
        for value in costs.values_mut() {
            *value = amount::times(*value, 1 + corvid_ast::MAX_PROMPT_TOOL_CALLS as u64);
        }
    }
    // Structured-output auto-repair (`with repair N`) may re-ask
    // the model up to N extra times, and every attempt spends real
    // cost/tokens/latency — the interpreter accumulates the failed
    // attempts' cost onto the result. The WORST-CASE analysis must
    // match, or `@budget` verifies a bound the runtime can exceed:
    // a $0.30 prompt with `repair 2` is a $0.90 worst case.
    if let Some(repair) = prompt.stream.repair {
        for value in costs.values_mut() {
            *value = amount::times(*value, 1 + repair as u64);
        }
    }
    // Multi-dispatch clauses spend per MODEL CALL, and the runtime
    // sums those costs onto the result — the worst-case analysis
    // must match or `@budget` verifies a bound the runtime exceeds:
    //   - ensemble: every member fires concurrently (+1 when a
    //     disagreement-escalation member is configured);
    //   - progressive: worst case every stage runs;
    //   - adversarial: propose + challenge + adjudicate = 3 calls.
    // `route` and `rollout` pick ONE model per call: 1x.
    let dispatch_calls: u64 = if let Some(ensemble) = &prompt.ensemble {
        (ensemble.models.len() + usize::from(ensemble.disagreement_escalation.is_some())) as u64
    } else if let Some(progressive) = &prompt.progressive {
        progressive.stages.len() as u64
    } else if prompt.adversarial.is_some() {
        3
    } else {
        1
    };
    if dispatch_calls > 1 {
        for value in costs.values_mut() {
            *value = amount::times(*value, dispatch_calls);
        }
    }
    // A judged output guard (slice 50l) runs an LLM judge after
    // every attempt — one extra model call per attempt, worst-case
    // approximated at the prompt's own per-call cost.
    if prompt.stream.judged.is_some() {
        for value in costs.values_mut() {
            *value = amount::times(*value, 2);
        }
    }
    // An `adversarial` check sends no request of its own: it asks its three
    // stages, which are prompts, and is charged what each of them is. Its
    // own declared costs, counted three times above, stay a floor.
    let children = adversarial_stages(prompt, names, within);
    for (dimension, value) in &mut costs {
        let stages = children.iter().filter_map(|stage| stage.costs.get(dimension)).fold(Decimal::ZERO, |sum, stage| amount::add(sum, *stage));
        *value = (*value).max(stages);
    }
    CostTreeNode {
        name: prompt.name.name.clone(),
        kind: CostNodeKind::Prompt,
        costs,
        children,
        span: prompt.span,
        dangerous: false,
        file: None,
        model_calls: Some(prompt_calls(prompt, model_token_limit)),
    }
}

/// The three stages an `adversarial` check asks, in order, each as the
/// prompt it names. None for any other prompt.
fn adversarial_stages(prompt: &corvid_ast::PromptDecl, names: &PromptNames<'_, '_>, within: &mut Vec<String>) -> Vec<CostTreeNode> {
    let Some(check) = &prompt.adversarial else { return Vec::new() };
    within.push(prompt.name.name.clone());
    let stages = [&check.proposer, &check.challenger, &check.adjudicator]
        .into_iter()
        .map(|stage| match (names.prompt)(&stage.name) {
            Some(found) if !within.contains(&stage.name) => prompt_node_within(found, names, within),
            _ => CostTreeNode {
                name: stage.name.clone(),
                kind: CostNodeKind::Prompt,
                costs: zero_costs(),
                children: Vec::new(),
                span: stage.span,
                dangerous: false,
                file: None,
                model_calls: Some(PromptCalls::unknown(
                    UnknownKind::Recursion,
                    &stage.name,
                    format!("Prompt {} is a stage of its own check, and nothing bounds how deep it goes.", stage.name),
                )),
            },
        })
        .collect();
    within.pop();
    stages
}

/// Per dimension, the most any one model file the prompt can reach costs
/// per call, over every model its dispatch clauses name.
fn dearest_local_model(
    prompt: &corvid_ast::PromptDecl,
    local_model_costs: &dyn Fn(&str) -> Option<HashMap<String, Decimal>>,
) -> HashMap<String, Decimal> {
    let models = prompt.named_models();
    let mut dearest: HashMap<String, Decimal> = HashMap::new();
    for costs in models.iter().filter_map(|model| local_model_costs(&model.name)) {
        for (dimension, value) in costs {
            let slot = dearest.entry(dimension).or_insert(Decimal::ZERO);
            *slot = (*slot).max(value);
        }
    }
    dearest
}


fn numeric_dimensions_from_profile(profile: &ComposedProfile) -> HashMap<String, Decimal> {
    let mut costs = zero_costs();
    for dim in COST_DIMENSIONS {
        let value = match profile.dimensions.get(dim) {
            Some(DimensionValue::Cost(value)) => *value,
            Some(DimensionValue::Number(value)) => amount::from_number(*value),
            _ => Decimal::ZERO,
        };
        costs.insert(dim.to_string(), value);
    }
    costs
}

fn rename_tree(mut tree: CostTreeNode, name: &str) -> CostTreeNode {
    tree.name = name.to_string();
    tree
}

/// The `between` bounds of every refined `Int` parameter in `file`, by
/// the local its name binds.
fn refined_param_bounds(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
) -> HashMap<corvid_resolve::LocalId, (i64, i64)> {
    refined_params(file, resolved, |refinement| refinement.int_bounds())
}

/// The most items of every length-refined parameter in `file` (a `List`
/// or `String` with `len_between`), by the local its name binds.
fn refined_param_lengths(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
) -> HashMap<corvid_resolve::LocalId, u64> {
    refined_params(file, resolved, |refinement| refinement.length_bounds().map(|(_, max)| max))
}

/// `bound` of each refined parameter in `file`, by its local.
fn refined_params<T>(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    bound: impl Fn(&corvid_ast::Refinement) -> Option<T>,
) -> HashMap<corvid_resolve::LocalId, T> {
    let mut out = HashMap::new();
    // A parameter the body rebinds (`limit = 1000`, `limit += 1`) is
    // checked only when the call starts, so its later values may leave
    // the refinement: only a parameter never rebound bounds a loop.
    let mut add = |params: &[corvid_ast::Param], body: &corvid_ast::Block| {
        let mut rebound = HashSet::new();
        rebound_locals(body, resolved, &mut rebound);
        for param in params {
            if let (Some(refinement), Some(corvid_resolve::Binding::Local(local))) =
                (&param.refinement, resolved.bindings.get(&param.name.span))
            {
                if let (false, Some(value)) = (rebound.contains(local), bound(refinement)) {
                    out.insert(*local, value);
                }
            }
        }
    };
    for decl in &file.decls {
        match decl {
            corvid_ast::Decl::Agent(agent) => add(&agent.params, &agent.body),
            corvid_ast::Decl::Fn(f) => add(&f.params, &f.body),
            _ => {}
        }
    }
    out
}

/// Every local a `let` or an assignment in `block` binds again.
fn rebound_locals(block: &corvid_ast::Block, resolved: &corvid_resolve::Resolved, out: &mut HashSet<corvid_resolve::LocalId>) {
    use corvid_ast::Stmt;
    let local_at = |span: &corvid_ast::Span, out: &mut HashSet<corvid_resolve::LocalId>| {
        if let Some(corvid_resolve::Binding::Local(local)) = resolved.bindings.get(span) {
            out.insert(*local);
        }
    };
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, .. } => local_at(&name.span, out),
            Stmt::Assign { target: corvid_ast::Expr::Ident { name, .. }, .. } => local_at(&name.span, out),
            Stmt::If { then_block, else_block, .. } => {
                rebound_locals(then_block, resolved, out);
                if let Some(block) = else_block {
                    rebound_locals(block, resolved, out);
                }
            }
            Stmt::For { body, .. } | Stmt::While { body, .. } | Stmt::Atomic { body, .. } => {
                rebound_locals(body, resolved, out)
            }
            _ => {}
        }
    }
}

