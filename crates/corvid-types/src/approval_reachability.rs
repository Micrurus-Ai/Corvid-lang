//! Approval reachability analysis for production entrypoints.
//!
//! This pass is intentionally separate from expression typechecking. The
//! local checker proves a dangerous call has an in-scope approval token; this
//! pass starts from externally reachable surfaces (HTTP routes, schedules, and
//! exported agents) and records the entrypoint path that can reach an
//! unapproved dangerous tool.
//!
//! The walk follows a call into another `.cor` module, by a `use` name or
//! `alias.name`, into the agent it reaches there, with that module's own
//! record of its method calls and its own imports, so a route that reaches
//! a dangerous tool through an imported agent is named as it is when the
//! agent is in the same file. Such a path is reported at the call in this
//! file that leaves it, since the dangerous call itself is in another file.
//! The call into a module is resolved by the effect analyzer's
//! `imported_callee`, not a resolution of its own.

use crate::checker::{pascal_case, snake_case};
use crate::effects::{imported_callee, module_method_calls, CalledTool, CostImports, MethodCalls};
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{
    AgentDecl, Block, Decl, Effect, Expr, HttpRouteDecl, ScheduleDecl, Span, Stmt,
    Visibility,
};
use corvid_resolve::{Binding, DeclKind, DefId, Resolved, ResolvedModule};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

pub(crate) fn check_approval_reachability(
    file: &corvid_ast::File,
    resolved: &Resolved,
    methods: &MethodCalls,
    imports: Option<&CostImports<'_>>,
) -> Vec<TypeError> {
    let root = Rc::new(Place {
        path: None,
        file,
        resolved,
        methods,
        imports: imports.map(|imports| CostImports {
            all_modules: imports.all_modules,
            here: imports.here.clone(),
            config: imports.config,
        }),
        index: ReachabilityIndex::new(file, resolved),
    });
    let mut pass = ReachabilityPass {
        modules: HashMap::new(),
        reported: HashSet::new(),
        errors: Vec::new(),
    };
    pass.check_file(&root);
    pass.errors
}

/// A file the walk is in: the one being checked, or a module it imports.
struct Place<'a> {
    /// The module's path; `None` for the file being checked.
    path: Option<PathBuf>,
    file: &'a corvid_ast::File,
    resolved: &'a Resolved,
    /// What each call written as a method reaches, as the checker resolved
    /// it for this file.
    methods: &'a MethodCalls,
    /// How a call out of this file into another module is resolved.
    imports: Option<CostImports<'a>>,
    index: ReachabilityIndex<'a>,
}

/// Where the walk is: the place, and, once it has left the file being
/// checked, the call in that file that left it.
#[derive(Clone, Copy)]
struct At<'p, 'a> {
    place: &'p Place<'a>,
    left_at: Option<Span>,
}

struct ReachabilityIndex<'a> {
    tools: HashMap<DefId, CalledTool<'a>>,
    agents: HashMap<DefId, &'a AgentDecl>,
    agents_by_name: HashMap<&'a str, DefId>,
}

impl<'a> ReachabilityIndex<'a> {
    fn new(file: &'a corvid_ast::File, resolved: &Resolved) -> Self {
        let mut tools = HashMap::new();
        let mut agents = HashMap::new();
        let mut agents_by_name = HashMap::new();
        for decl in &file.decls {
            match decl {
                Decl::Tool(tool) => {
                    if let Some(def_id) = resolved.symbols.lookup_def(&tool.name.name) {
                        tools.insert(def_id, tool.into());
                    }
                }
                Decl::Connector(connector) => {
                    for op in &connector.operations {
                        if let Some(def_id) = resolved.symbols.lookup_def(&op.name.name) {
                            tools.insert(def_id, op.into());
                        }
                    }
                }
                Decl::Agent(agent) => {
                    if let Some(def_id) = resolved.symbols.lookup_def(&agent.name.name) {
                        agents.insert(def_id, agent);
                        agents_by_name.insert(agent.name.name.as_str(), def_id);
                    }
                }
                Decl::Extend(ext) => {
                    let Some(type_def_id) = resolved.symbols.lookup_def(&ext.type_name.name) else {
                        continue;
                    };
                    let Some(method_table) = resolved.methods.get(&type_def_id) else {
                        continue;
                    };
                    for method in &ext.methods {
                        let Some(entry) = method_table.get(&method.name().name) else {
                            continue;
                        };
                        match &method.kind {
                            corvid_ast::ExtendMethodKind::Tool(tool) => {
                                tools.insert(entry.def_id, tool.into());
                            }
                            corvid_ast::ExtendMethodKind::Agent(agent) => {
                                agents.insert(entry.def_id, agent);
                            }
                            corvid_ast::ExtendMethodKind::Prompt(_) => {}
                        }
                    }
                }
                _ => {}
            }
        }
        Self {
            tools,
            agents,
            agents_by_name,
        }
    }
}

#[derive(Clone)]
struct ApprovalToken {
    label: String,
    arity: usize,
}

/// An agent the walk is inside: the module it is in (`None` for the file
/// being checked) and its `DefId` there.
type Visiting = HashSet<(Option<PathBuf>, DefId)>;

struct ReachabilityPass<'a> {
    /// Each imported module the walk has entered, built once.
    modules: HashMap<PathBuf, Rc<Place<'a>>>,
    /// Each path already reported, so an imported agent that reaches the
    /// same tool twice is named once at the call that leaves this file.
    reported: HashSet<(String, String, Span)>,
    errors: Vec<TypeError>,
}

impl<'a> ReachabilityPass<'a> {
    fn check_file(&mut self, root: &Place<'a>) {
        let here = At { place: root, left_at: None };
        for decl in &root.file.decls {
            match decl {
                Decl::Server(server) => {
                    for route in &server.routes {
                        self.check_route(here, &server.name.name, route);
                    }
                }
                Decl::Schedule(schedule) => self.check_schedule(here, schedule),
                Decl::Agent(agent)
                    if agent.visibility == Visibility::Public || agent.extern_abi.is_some() =>
                {
                    self.check_agent_entry(here, agent)
                }
                _ => {}
            }
        }
    }

    /// The place of an imported `module`, built the first time the walk
    /// enters it: its own declarations, method calls and imports.
    fn place_of(&mut self, module: &'a ResolvedModule, imports: &CostImports<'a>) -> Rc<Place<'a>> {
        self.modules
            .entry(module.path.clone())
            .or_insert_with(|| {
                Rc::new(Place {
                    path: Some(module.path.clone()),
                    file: module.file.as_ref(),
                    resolved: module.resolved.as_ref(),
                    methods: module_method_calls(module),
                    imports: Some(CostImports {
                        all_modules: imports.all_modules,
                        here: module.imports.clone(),
                        config: imports.config,
                    }),
                    index: ReachabilityIndex::new(module.file.as_ref(), module.resolved.as_ref()),
                })
            })
            .clone()
    }

    fn check_route(&mut self, at: At<'_, 'a>, server: &str, route: &'a HttpRouteDecl) {
        let entrypoint = format!(
            "route {} {} on server `{server}`",
            route.method.as_str(),
            route.path
        );
        self.check_block(at, &entrypoint, &route.body, Vec::new(), &mut Visiting::new());
    }

    fn check_schedule(&mut self, at: At<'_, 'a>, schedule: &'a ScheduleDecl) {
        let entrypoint = format!("schedule `{}` in zone `{}`", schedule.cron, schedule.zone);
        for arg in &schedule.args {
            self.check_expr(at, &entrypoint, arg, &[], &mut Visiting::new());
        }
        // The agent each run calls, when a `use` name brings it in from
        // another module: resolved as the same call written in code is
        // (`imported_callee`), walked in its module and reported at the
        // schedule's target.
        let place = at.place;
        if let Some(imports) = place.imports.as_ref() {
            if let Some((module, name, kind)) =
                imported_callee(&schedule.target_callee(), place.file, place.resolved, imports)
            {
                if kind == DeclKind::Agent {
                    let there = self.place_of(module, imports);
                    if let Some(def_id) = there.resolved.symbols.lookup_def(&name) {
                        let at = At { place: &there, left_at: Some(schedule.target.span) };
                        self.check_agent_body(at, &entrypoint, def_id, &mut Visiting::new());
                    }
                }
                return;
            }
        }
        // An agent of this file: the one the resolver bound the target to.
        if let Some(corvid_resolve::Binding::Decl(def_id)) = place.resolved.bindings.get(&schedule.target.span) {
            if place.resolved.symbols.get(*def_id).kind == DeclKind::Agent {
                self.check_agent_body(at, &entrypoint, *def_id, &mut Visiting::new());
            }
        }
    }

    fn check_agent_entry(&mut self, at: At<'_, 'a>, agent: &'a AgentDecl) {
        let Some(def_id) = at.place.index.agents_by_name.get(agent.name.name.as_str()) else {
            return;
        };
        let entrypoint = format!("agent `{}`", agent.name.name);
        self.check_agent_body(at, &entrypoint, *def_id, &mut Visiting::new());
    }

    fn check_agent_body(&mut self, at: At<'_, 'a>, entrypoint: &str, def_id: DefId, visiting: &mut Visiting) {
        let key = (at.place.path.clone(), def_id);
        if !visiting.insert(key.clone()) {
            return;
        }
        if let Some(agent) = at.place.index.agents.get(&def_id) {
            self.check_block(at, entrypoint, &agent.body, Vec::new(), visiting);
        }
        visiting.remove(&key);
    }

    fn check_block(
        &mut self,
        at: At<'_, 'a>,
        entrypoint: &str,
        block: &'a Block,
        mut approvals: Vec<ApprovalToken>,
        visiting: &mut Visiting,
    ) {
        for stmt in &block.stmts {
            self.check_stmt(at, entrypoint, stmt, &mut approvals, visiting);
        }
    }

    fn check_stmt(
        &mut self,
        at: At<'_, 'a>,
        entrypoint: &str,
        stmt: &'a Stmt,
        approvals: &mut Vec<ApprovalToken>,
        visiting: &mut Visiting,
    ) {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Yield { value, .. }
            | Stmt::Expr { expr: value, .. } => {
                self.check_expr(at, entrypoint, value, approvals, visiting);
            }
            Stmt::Assign { target, value, .. } => {
                self.check_expr(at, entrypoint, target, approvals, visiting);
                self.check_expr(at, entrypoint, value, approvals, visiting);
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    self.check_expr(at, entrypoint, value, approvals, visiting);
                }
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                self.check_expr(at, entrypoint, cond, approvals, visiting);
                self.check_block(at, entrypoint, then_block, approvals.clone(), visiting);
                if let Some(else_block) = else_block {
                    self.check_block(at, entrypoint, else_block, approvals.clone(), visiting);
                }
            }
            Stmt::For { iter, body, .. } => {
                self.check_expr(at, entrypoint, iter, approvals, visiting);
                self.check_block(at, entrypoint, body, approvals.clone(), visiting);
            }
            Stmt::Atomic { body, .. } => {
                self.check_block(at, entrypoint, body, approvals.clone(), visiting);
            }
            Stmt::While { cond, body, .. } => {
                self.check_expr(at, entrypoint, cond, approvals, visiting);
                self.check_block(at, entrypoint, body, approvals.clone(), visiting);
            }
            Stmt::Destructure { value, .. } => {
                self.check_expr(at, entrypoint, value, approvals, visiting);
            }
            Stmt::Parallel { arms, .. } => {
                for arm in arms {
                    self.check_expr(at, entrypoint, &arm.call, approvals, visiting);
                }
            }
            Stmt::Break { .. } | Stmt::Continue { .. } | Stmt::Pass { .. } => {}
            Stmt::Approve { action, .. } => {
                if let Expr::Call { callee, args, .. } = action {
                    if let Expr::Ident { name, .. } = &**callee {
                        approvals.push(ApprovalToken {
                            label: name.name.clone(),
                            arity: args.len(),
                        });
                    }
                    for arg in args {
                        self.check_expr(at, entrypoint, arg, approvals, visiting);
                    }
                } else {
                    self.check_expr(at, entrypoint, action, approvals, visiting);
                }
            }
        }
    }

    fn check_expr(
        &mut self,
        at: At<'_, 'a>,
        entrypoint: &str,
        expr: &'a Expr,
        approvals: &[ApprovalToken],
        visiting: &mut Visiting,
    ) {
        match expr {
            Expr::Call { callee, args, span } => {
                self.check_call(at, entrypoint, callee, args, *span, approvals, visiting);
                self.check_expr(at, entrypoint, callee, approvals, visiting);
                for arg in args {
                    self.check_expr(at, entrypoint, arg, approvals, visiting);
                }
            }
            Expr::FieldAccess { target, .. } | Expr::TryPropagate { inner: target, .. } => {
                self.check_expr(at, entrypoint, target, approvals, visiting);
            }
            Expr::Lambda { body, .. } => {
                self.check_expr(at, entrypoint, body, approvals, visiting);
            }
            Expr::ParallelFor { iterable, limit, body, .. } => {
                self.check_expr(at, entrypoint, iterable, approvals, visiting);
                self.check_expr(at, entrypoint, limit, approvals, visiting);
                self.check_expr(at, entrypoint, body, approvals, visiting);
            }
            Expr::StructLiteral { fields, spread, .. } => {
                for f in fields {
                    if let Some(v) = &f.value {
                        self.check_expr(at, entrypoint, v, approvals, visiting);
                    }
                }
                if let Some(s) = spread {
                    self.check_expr(at, entrypoint, s, approvals, visiting);
                }
            }
            Expr::Index { target, index, .. } => {
                self.check_expr(at, entrypoint, target, approvals, visiting);
                self.check_expr(at, entrypoint, index, approvals, visiting);
            }
            Expr::BinOp { left, right, .. } => {
                self.check_expr(at, entrypoint, left, approvals, visiting);
                self.check_expr(at, entrypoint, right, approvals, visiting);
            }
            Expr::UnOp { operand, .. } => self.check_expr(at, entrypoint, operand, approvals, visiting),
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.check_expr(at, entrypoint, scrutinee, approvals, visiting);
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        self.check_expr(at, entrypoint, g, approvals, visiting);
                    }
                    self.check_expr(at, entrypoint, &arm.body, approvals, visiting);
                }
            }
            Expr::MapLiteral { entries, .. } => {
                for (k, v) in entries {
                    self.check_expr(at, entrypoint, k, approvals, visiting);
                    self.check_expr(at, entrypoint, v, approvals, visiting);
                }
            }
            Expr::List { items, .. } => {
                for item in items {
                    self.check_expr(at, entrypoint, item, approvals, visiting);
                }
            }
            Expr::TrustBoundary { inner: body, .. } => {
                self.check_expr(at, entrypoint, body, approvals, visiting);
            }
            Expr::TryRetry { body, fallback, .. } => {
                self.check_expr(at, entrypoint, body, approvals, visiting);
                if let Some(fallback) = fallback {
                    self.check_expr(at, entrypoint, fallback, approvals, visiting);
                }
            }
            Expr::Replay {
                trace,
                arms,
                else_body,
                ..
            } => {
                self.check_expr(at, entrypoint, trace, approvals, visiting);
                for arm in arms {
                    self.check_expr(at, entrypoint, &arm.body, approvals, visiting);
                }
                self.check_expr(at, entrypoint, else_body, approvals, visiting);
            }
            Expr::Literal { .. } | Expr::Ident { .. } => {}
        }
    }


    #[allow(clippy::too_many_arguments)]
    fn check_call(
        &mut self,
        at: At<'_, 'a>,
        entrypoint: &str,
        callee: &'a Expr,
        args: &'a [Expr],
        span: Span,
        approvals: &[ApprovalToken],
        visiting: &mut Visiting,
    ) {
        let place = at.place;
        // A call into another `.cor` module: the tool, or the agent's body,
        // in the module that declares it.
        if let Some(imports) = place.imports.as_ref() {
            if let Some((module, name, kind)) = imported_callee(callee, place.file, place.resolved, imports) {
                let left_at = at.left_at.or(Some(span));
                match kind {
                    DeclKind::Tool => {
                        if let Some(tool) = crate::effects::find_tool(module.file.as_ref(), &name) {
                            self.check_tool_call(at, entrypoint, tool, &name, args.len(), span, approvals);
                        }
                    }
                    DeclKind::Agent => {
                        let there = self.place_of(module, imports);
                        if let Some(def_id) = there.resolved.symbols.lookup_def(&name) {
                            let at = At { place: &there, left_at };
                            self.check_agent_body(at, entrypoint, def_id, visiting);
                        }
                    }
                    _ => {}
                }
                return;
            }
        }
        // A call by name, or `value.name(...)` reaching a declared method,
        // whose receiver is its first argument, as the checker counts it.
        let (def_id, name, arity) = match callee {
            Expr::Ident { name, .. } => {
                let Some(Binding::Decl(def_id)) = place.resolved.bindings.get(&name.span) else {
                    return;
                };
                (*def_id, name, args.len())
            }
            Expr::FieldAccess { field, .. } => {
                let Some(def_id) = crate::effects::method_call_target(callee, place.methods) else {
                    return;
                };
                (def_id, field, args.len() + 1)
            }
            _ => return,
        };
        match place.resolved.symbols.get(def_id).kind {
            DeclKind::Tool => {
                if let Some(&tool) = place.index.tools.get(&def_id) {
                    self.check_tool_call(at, entrypoint, tool, name.name.as_str(), arity, span, approvals);
                }
            }
            DeclKind::Agent => self.check_agent_body(at, entrypoint, def_id, visiting),
            _ => {}
        }
    }

    /// A call of `tool`, named `tool_name` and given `arity` arguments, at
    /// `span` in the place `at` is in. Outside the file being checked, the
    /// path is reported at the call in that file that left it.
    #[allow(clippy::too_many_arguments)]
    fn check_tool_call(
        &mut self,
        at: At<'_, 'a>,
        entrypoint: &str,
        tool: CalledTool<'a>,
        tool_name: &str,
        arity: usize,
        span: Span,
        approvals: &[ApprovalToken],
    ) {
        if !matches!(tool.effect, Effect::Dangerous) {
            return;
        }
        let approved = approvals.iter().any(|approval| {
            snake_case(&approval.label) == tool_name && approval.arity == arity
        });
        if approved {
            return;
        }
        let span = at.left_at.unwrap_or(span);
        if !self.reported.insert((entrypoint.to_string(), tool_name.to_string(), span)) {
            return;
        }
        self.errors.push(TypeError::with_guarantee(
            TypeErrorKind::ApprovalReachabilityViolation {
                entrypoint: entrypoint.to_string(),
                tool: tool_name.to_string(),
                expected_approve_label: pascal_case(tool_name),
                arity,
            },
            span,
            "approval.reachable_entrypoints_require_contract",
        ));
    }
}
