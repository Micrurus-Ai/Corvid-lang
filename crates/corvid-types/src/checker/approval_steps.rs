//! The approval steps an entry point can reach on one request
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! An entry point behind `@approval` that can reach more than one
//! `approve` asks for each in turn, and must say whether one person may
//! approve every step (`reviewers:`). This counts the `approve` statements
//! it can reach, through the agents it calls, to two: one in a loop or a
//! parallel body, or in an agent that calls itself, can be reached more
//! than once and counts as two. It also gathers the roles the reachable
//! statements name with `by`, for the checker to check as it checks the
//! policy's role.
//!
//! `block_reaches_approval` (`decl.rs`) answers only whether any `approve`
//! is reachable; this answers how many, and which roles they name.

use super::Checker;
use corvid_ast::{visit, Block, Expr, Span, Stmt};
use corvid_resolve::{Binding, DefId};
use std::collections::HashMap;

/// The `approve` statements an entry point can reach.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct ApprovalSteps {
    /// How many it can reach on one request, counted to two.
    pub(super) count: usize,
    /// The label of each reachable statement, in the order found, once.
    pub(super) labels: Vec<String>,
    /// The roles reachable statements name with `by`, each with the span
    /// of its statement.
    pub(super) by: Vec<(String, Span)>,
}

impl ApprovalSteps {
    fn add(&mut self, other: ApprovalSteps) {
        self.count = (self.count + other.count).min(2);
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
        walk.block(block)
    }
}

struct Walk<'c, 'a> {
    checker: &'c Checker<'a>,
    /// Each agent's steps, once worked out.
    agents: HashMap<DefId, ApprovalSteps>,
    /// The agents being worked out, outermost first: a call to one of
    /// them is a call back into itself.
    stack: Vec<DefId>,
    /// The agents some call reaches again while they are worked out.
    recursive: std::collections::HashSet<DefId>,
    /// Whether a call went back into an agent being worked out since the
    /// current agent was entered.
    back_edge: bool,
}

impl Walk<'_, '_> {
    fn block(&mut self, block: &Block) -> ApprovalSteps {
        let mut statements = Vec::new();
        let mut expressions = Vec::new();
        visit::walk_block(block, &mut |stmt| statements.push(stmt), &mut |expr| expressions.push(expr));
        let mut steps = ApprovalSteps::default();
        for stmt in statements {
            match stmt {
                Stmt::Approve { action, by, span } => {
                    steps.add(ApprovalSteps {
                        count: 1,
                        labels: label_of(action).into_iter().collect(),
                        by: by.iter().map(|role| (role.clone(), *span)).collect(),
                    });
                }
                // The loop's body is counted again here, as one reached
                // more than once; the walk above counted it once already.
                Stmt::For { body, .. } | Stmt::While { body, .. } => {
                    let inner = self.block(body).repeated();
                    steps.add(inner);
                }
                _ => {}
            }
        }
        for expr in expressions {
            steps.add(self.expr(expr));
        }
        steps
    }

    /// What one expression itself reaches: an agent it calls, or a
    /// parallel body, reached once per item.
    fn expr(&mut self, expr: &Expr) -> ApprovalSteps {
        match expr {
            Expr::Call { callee, .. } => match self.called_agent(callee) {
                Some(agent) => self.agent(agent),
                None => ApprovalSteps::default(),
            },
            Expr::ParallelFor { body, .. } => {
                let mut inner = Vec::new();
                visit::walk_expr(body, &mut |expr| inner.push(expr));
                let mut steps = ApprovalSteps::default();
                for expr in inner {
                    if !matches!(expr, Expr::ParallelFor { .. }) {
                        steps.add(self.expr(expr));
                    }
                }
                steps.repeated()
            }
            _ => ApprovalSteps::default(),
        }
    }

    fn agent(&mut self, agent: DefId) -> ApprovalSteps {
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
        let Some(decl) = self.checker.agents_by_id.get(&agent) else { return ApprovalSteps::default() };
        let outer_back_edge = std::mem::replace(&mut self.back_edge, false);
        self.stack.push(agent);
        let mut steps = self.block(&decl.body);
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

    fn called_agent(&self, callee: &Expr) -> Option<DefId> {
        called_agent(callee, self.checker)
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
