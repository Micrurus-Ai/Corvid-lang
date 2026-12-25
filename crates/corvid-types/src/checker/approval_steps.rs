//! The approval steps an entry point can reach on one request
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! An entry point behind `@approval` that can reach more than one approval
//! step asks for each in turn, and must say whether one person may approve
//! every step (`reviewers:`). A step is an `approve` statement, or a call
//! the runtime asks a person about itself (`runtime_approvals.rs`): a call
//! to an untrusted MCP server, or to a confidence-gated tool. This counts
//! the steps it can reach, through the agents it calls, in this file and
//! in the modules it imports, to two: one in a loop or a parallel body, or
//! in an agent that calls itself, can be reached more than once and counts
//! as two. It also gathers the roles the reachable statements name with
//! `by`, for the checker to check as it checks the policy's role.
//!
//! An `approve` written in an imported module counts as one written in the
//! entry point's own file: the request stops at it just the same. This is
//! the one walk that answers whether an entry point can reach an `approve`
//! at all (`approves`), how many steps, which ones, and which roles they
//! name.

use super::runtime_approvals::{AskedByRuntime, Place};
use super::Checker;
use corvid_ast::{visit, Block, Expr, Span, Stmt};
use corvid_resolve::{Binding, DeclKind, DefId};
use std::collections::HashMap;
use std::path::PathBuf;

/// The approval steps an entry point can reach.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct ApprovalSteps {
    /// How many it can reach on one request, counted to two.
    pub(super) count: usize,
    /// The label of each reachable step, in the order found, once.
    pub(super) labels: Vec<String>,
    /// Whether it can reach an `approve` statement, in its own file or in
    /// a module it imports.
    pub(super) approves: bool,
    /// The roles reachable statements name with `by`, each with the span
    /// of its statement, or `None` for a statement in an imported module,
    /// whose span is not in the file being checked.
    pub(super) by: Vec<(String, Option<Span>)>,
    /// The steps the runtime asks for itself, in the order found, once.
    pub(super) asked_by_runtime: Vec<AskedByRuntime>,
}

impl ApprovalSteps {
    fn add(&mut self, other: ApprovalSteps) {
        self.count = (self.count + other.count).min(2);
        self.approves |= other.approves;
        for label in other.labels {
            if !self.labels.contains(&label) {
                self.labels.push(label);
            }
        }
        for named in other.by {
            if !self.by.contains(&named) {
                self.by.push(named);
            }
        }
        for asked in other.asked_by_runtime {
            if !self.asked_by_runtime.contains(&asked) {
                self.asked_by_runtime.push(asked);
            }
        }
    }

    fn repeated(mut self) -> ApprovalSteps {
        if self.count > 0 {
            self.count = 2;
        }
        self
    }
}

impl<'a> Checker<'a> {
    /// The approval steps `block`, an entry point's body, can reach.
    pub(super) fn approval_steps(&self, block: &Block) -> ApprovalSteps {
        let mut walk = Walk { checker: self, agents: HashMap::new(), stack: Vec::new(), recursive: Default::default(), back_edge: false };
        walk.block(block, Place::Root)
    }
}

/// An agent, of the file being checked or of a module it imports.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum AgentKey {
    Root(DefId),
    Module { path: PathBuf, name: String },
}

struct Walk<'c, 'a> {
    checker: &'c Checker<'a>,
    /// Each agent's steps, once worked out.
    agents: HashMap<AgentKey, ApprovalSteps>,
    /// The agents being worked out, outermost first: a call to one of
    /// them is a call back into itself.
    stack: Vec<AgentKey>,
    /// The agents some call reaches again while they are worked out.
    recursive: std::collections::HashSet<AgentKey>,
    /// Whether a call went back into an agent being worked out since the
    /// current agent was entered.
    back_edge: bool,
}

impl<'a> Walk<'_, 'a> {
    fn block(&mut self, block: &Block, place: Place<'a>) -> ApprovalSteps {
        let mut statements = Vec::new();
        let mut expressions = Vec::new();
        visit::walk_block(block, &mut |stmt| statements.push(stmt), &mut |expr| expressions.push(expr));
        let mut steps = ApprovalSteps::default();
        for stmt in statements {
            match stmt {
                // An `approve` of the file being checked, or of a module
                // it imports: the request stops at either.
                Stmt::Approve { action, by, span } => {
                    let at = matches!(place, Place::Root).then_some(*span);
                    steps.add(ApprovalSteps {
                        count: 1,
                        approves: true,
                        labels: label_of(action).into_iter().collect(),
                        by: by.iter().map(|role| (role.clone(), at)).collect(),
                        asked_by_runtime: Vec::new(),
                    });
                }
                // The loop's body is counted again here, as one reached
                // more than once; the walk above counted it once already.
                Stmt::For { body, .. } | Stmt::While { body, .. } => {
                    let inner = self.block(body, place).repeated();
                    steps.add(inner);
                }
                _ => {}
            }
        }
        for expr in expressions {
            steps.add(self.expr(expr, place));
        }
        steps
    }

    /// What one expression itself reaches: a step the runtime asks for at
    /// a call, an agent it calls, or a parallel body, reached once per item.
    fn expr(&mut self, expr: &Expr, place: Place<'a>) -> ApprovalSteps {
        match expr {
            Expr::Call { callee, args, .. } => {
                let mut steps = ApprovalSteps::default();
                if let Some(asked) = self.checker.asked_by_runtime(callee, args, place) {
                    steps.add(ApprovalSteps {
                        count: 1,
                        approves: false,
                        labels: vec![asked.label()],
                        by: Vec::new(),
                        asked_by_runtime: vec![asked],
                    });
                }
                if let Some(agent) = self.called_agent(callee, place) {
                    steps.add(self.agent(agent));
                }
                steps
            }
            Expr::ParallelFor { body, .. } => {
                let mut inner = Vec::new();
                visit::walk_expr(body, &mut |expr| inner.push(expr));
                let mut steps = ApprovalSteps::default();
                for expr in inner {
                    if !matches!(expr, Expr::ParallelFor { .. }) {
                        steps.add(self.expr(expr, place));
                    }
                }
                steps.repeated()
            }
            _ => ApprovalSteps::default(),
        }
    }

    fn agent(&mut self, agent: AgentKey) -> ApprovalSteps {
        if self.stack.contains(&agent) {
            // A call back into an agent being worked out, directly or
            // through others: whatever it reaches, it can reach again.
            self.recursive.insert(agent);
            self.back_edge = true;
            return ApprovalSteps::default();
        }
        if let Some(known) = self.agents.get(&agent) {
            return known.clone();
        }
        let Some((body, place)) = self.body_of(&agent) else { return ApprovalSteps::default() };
        let outer_back_edge = std::mem::replace(&mut self.back_edge, false);
        self.stack.push(agent.clone());
        let mut steps = self.block(body, place);
        self.stack.pop();
        if self.recursive.contains(&agent) {
            steps = steps.repeated();
        }
        // An answer worked out while a call went back into an agent still
        // being worked out is partial for any other caller; it is kept
        // only when it is whole.
        if !self.back_edge {
            self.agents.insert(agent, steps.clone());
        }
        self.back_edge |= outer_back_edge;
        steps
    }

    /// The body of `agent`, and where it is written.
    fn body_of(&self, agent: &AgentKey) -> Option<(&'a Block, Place<'a>)> {
        match agent {
            AgentKey::Root(id) => self.checker.agents_by_id.get(id).map(|decl| (&decl.body, Place::Root)),
            AgentKey::Module { path, name } => {
                let module = self.checker.module_resolution?.lookup_by_path(path)?;
                let decl = crate::effects::find_agent(module.file.as_ref(), name)?;
                Some((&decl.body, Place::Module(module)))
            }
        }
    }

    /// The agent a call's callee names, in `place` or in a module it
    /// imports.
    fn called_agent(&self, callee: &Expr, place: Place<'a>) -> Option<AgentKey> {
        match place {
            Place::Root => {
                if let Some(id) = called_agent(callee, self.checker) {
                    return Some(AgentKey::Root(id));
                }
            }
            Place::Module(module) => {
                if let Expr::Ident { name, .. } = callee {
                    if let Some(Binding::Decl(id)) = module.resolved.bindings.get(&name.span) {
                        let entry = module.resolved.symbols.get(*id);
                        if entry.kind == DeclKind::Agent {
                            return Some(AgentKey::Module { path: module.path.clone(), name: entry.name.clone() });
                        }
                    }
                }
            }
        }
        let (file, resolved) = self.checker.place_source(place);
        let imports = self.checker.place_imports(place)?;
        let (module, name, kind) = crate::effects::imported_callee(callee, file, resolved, &imports)?;
        (kind == DeclKind::Agent).then(|| AgentKey::Module { path: module.path.clone(), name })
    }
}

/// The agent a call's callee names, by its binding or as a method.
fn called_agent(callee: &Expr, checker: &Checker<'_>) -> Option<DefId> {
    match callee {
        Expr::Ident { name, .. } => match checker.bindings.get(&name.span) {
            Some(Binding::Decl(def_id)) if checker.agents_by_id.contains_key(def_id) => Some(*def_id),
            _ => None,
        },
        Expr::FieldAccess { target, field, .. } => match checker.types.get(&target.span()) {
            Some(crate::types::Type::Struct(type_id)) => checker
                .methods
                .get(type_id)
                .and_then(|entries| entries.get(&field.name))
                .filter(|entry| entry.kind == corvid_resolve::resolver::MethodKind::Agent)
                .map(|entry| entry.def_id)
                .filter(|def_id| checker.agents_by_id.contains_key(def_id)),
            _ => None,
        },
        _ => None,
    }
}

/// The label an `approve` asks for: `Refund` in `approve Refund(id)`.
fn label_of(action: &Expr) -> Option<String> {
    match action {
        Expr::Call { callee, .. } => match callee.as_ref() {
            Expr::Ident { name, .. } => Some(name.name.clone()),
            Expr::FieldAccess { field, .. } => Some(field.name.clone()),
            _ => None,
        },
        _ => None,
    }
}
