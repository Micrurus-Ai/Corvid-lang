//! Effect profiles of calls (slice 52d-1; agent activity AA-2).
//!
//! Before a `parallel:` block runs, the runtime computes each arm's
//! **effect profile** — the transitive worst-case cost of every tool /
//! prompt the arm can reach, and whether all of them are reversible —
//! plus the combined profile of the whole block. This is the awareness
//! that effect-aware scheduling (52d) is built on: the combined cost is
//! recorded for observability, and the per-arm reversibility feeds the
//! cancellation×reversibility rule (52d-2) — a branch that has reached a
//! non-reversible tool is past a boundary that must not be cancelled.
//!
//! The same walk decides whether an action can be undone
//! ([`agent_undo_profile`]), in a strict mode: undo restores only the table
//! rows a change wrote, so anything the walk cannot see is irreversible, and
//! it looks inside every body an action can run, a fan-out's, a lambda's and
//! an `atomic:` block's included.
//!
//! The per-tool `effect_cost` / `effect_reversible` are pre-computed in
//! the IR (from the effect registry at lower time), so this walk needs
//! no registry access at runtime — it just sums and ANDs.

use crate::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrFile, IrStmt};
use std::collections::HashSet;

/// The composed effect profile of one `parallel` arm (or a whole
/// block): the summed worst-case cost of the tools/prompts it can reach
/// and whether every one of them is reversible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmEffectProfile {
    /// Exact (exact money XM-1).
    pub cost: corvid_decimal::Decimal,
    pub reversible: bool,
}

impl ArmEffectProfile {
    pub fn zero() -> Self {
        Self {
            cost: corvid_decimal::Decimal::ZERO,
            reversible: true,
        }
    }

    /// Combine sibling arms: costs SUM (every arm runs — the `parallel`
    /// operator's Sum semantics), reversibility ANDs (the block is
    /// reversible only if every arm is).
    pub fn combine(self, other: Self) -> Self {
        Self {
            // A worst case past what `Decimal` holds is held at the
            // largest amount, as the cost analysis holds it.
            cost: corvid_types::effects::amount::add(self.cost, other.cost),
            reversible: self.reversible && other.reversible,
        }
    }

    fn irreversible() -> Self {
        Self { cost: corvid_decimal::Decimal::ZERO, reversible: false }
    }
}

/// Compute one arm's transitive effect profile by walking its call
/// expression. Every reachable tool contributes its pre-computed
/// `effect_cost` (summed) and `effect_reversible` (AND-ed); prompts
/// contribute their `effect_cost` (reversible — an LLM call has no
/// external side effect beyond its cost); agent calls recurse into the
/// callee body. A `visited` set of agent names bounds recursion.
pub fn arm_effect_profile(ir: &IrFile, call: &IrExpr) -> ArmEffectProfile {
    Walk::new(ir, false).expr(call)
}

/// The combined profile of every arm in a `parallel` block, plus each
/// arm's individual profile in arm order.
pub fn block_effect_profile(ir: &IrFile, calls: &[&IrExpr]) -> (ArmEffectProfile, Vec<ArmEffectProfile>) {
    let per_arm: Vec<ArmEffectProfile> = calls.iter().map(|c| arm_effect_profile(ir, c)).collect();
    let combined = per_arm
        .iter()
        .copied()
        .fold(ArmEffectProfile::zero(), ArmEffectProfile::combine);
    (combined, per_arm)
}

/// Whether a run of agent `name` can be undone by restoring the table rows
/// it wrote (agent activity AA-2): every tool it can reach is declared
/// reversible, and nothing it can reach is a call the walk cannot see.
/// Model calls, table operations and values count as reversible. `None`
/// when no agent has the name.
pub fn agent_undo_profile(ir: &IrFile, name: &str) -> Option<ArmEffectProfile> {
    let agent = ir.agents.iter().find(|agent| agent.name == name)?;
    let mut walk = Walk::new(ir, true);
    walk.visited.insert(name.to_string());
    Some(walk.block(&agent.body))
}

/// One walk: the program, the agents already entered, and whether it is the
/// strict walk undo takes.
struct Walk<'ir> {
    ir: &'ir IrFile,
    visited: HashSet<String>,
    strict: bool,
}

impl<'ir> Walk<'ir> {
    fn new(ir: &'ir IrFile, strict: bool) -> Self {
        Self { ir, visited: HashSet::new(), strict }
    }

    /// What the walk cannot see: reversible for scheduling, which only needs
    /// the tools it knows; irreversible for undo, which must be sure.
    fn unseen(&self) -> ArmEffectProfile {
        if self.strict { ArmEffectProfile::irreversible() } else { ArmEffectProfile::zero() }
    }

    fn expr(&mut self, expr: &IrExpr) -> ArmEffectProfile {
        let ir = self.ir;
        let mut acc = ArmEffectProfile::zero();
        match &expr.kind {
            IrExprKind::Call { kind, callee_name, args } => {
                match kind {
                    IrCallKind::Tool { .. } => match ir.tools.iter().find(|t| &t.name == callee_name) {
                        Some(tool) => {
                            acc = acc.combine(ArmEffectProfile { cost: tool.effect_cost, reversible: tool.effect_reversible });
                        }
                        None => acc = acc.combine(self.unseen()),
                    },
                    IrCallKind::Prompt { .. } => {
                        if let Some(prompt) = ir.prompts.iter().find(|p| &p.name == callee_name) {
                            acc = acc.combine(ArmEffectProfile { cost: prompt.effect_cost, reversible: true });
                        }
                    }
                    IrCallKind::Agent { .. } => {
                        if self.visited.insert(callee_name.clone()) {
                            match ir.agents.iter().find(|a| &a.name == callee_name) {
                                Some(agent) => acc = acc.combine(self.block(&agent.body)),
                                None => acc = acc.combine(self.unseen()),
                            }
                        }
                    }
                    // Building a value, and a local model, tokenizer,
                    // transcriber or embedder: no change outside the run.
                    IrCallKind::EnumConstructor { .. }
                    | IrCallKind::StructConstructor { .. }
                    | IrCallKind::Model { .. }
                    | IrCallKind::Tokenizer { .. }
                    | IrCallKind::Transcribe { .. }
                    | IrCallKind::Embed { .. } => {}
                    // A closure the walk cannot follow, a fixture, or a call
                    // the lowering could not name.
                    _ => acc = acc.combine(self.unseen()),
                }
                for a in args {
                    acc = acc.combine(self.expr(a));
                }
            }
            IrExprKind::BuiltinMethod { receiver, args, .. } => {
                acc = acc.combine(self.expr(receiver));
                for a in args {
                    acc = acc.combine(self.expr(a));
                }
            }
            IrExprKind::FieldAccess { target, .. } => acc = acc.combine(self.expr(target)),
            IrExprKind::Index { target, index } => {
                acc = acc.combine(self.expr(target));
                acc = acc.combine(self.expr(index));
            }
            IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
                acc = acc.combine(self.expr(left));
                acc = acc.combine(self.expr(right));
            }
            IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
                acc = acc.combine(self.expr(operand));
            }
            IrExprKind::Match { scrutinee, arms } => {
                acc = acc.combine(self.expr(scrutinee));
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        acc = acc.combine(self.expr(g));
                    }
                    acc = acc.combine(self.expr(&arm.body));
                }
            }
            IrExprKind::StructLiteral { fields, spread, .. } => {
                for (_, v) in fields {
                    acc = acc.combine(self.expr(v));
                }
                if let Some(s) = spread {
                    acc = acc.combine(self.expr(s));
                }
            }
            IrExprKind::List { items } => {
                for i in items {
                    acc = acc.combine(self.expr(i));
                }
            }
            IrExprKind::MapLiteral { keys, values } => {
                for e in keys.iter().chain(values.iter()) {
                    acc = acc.combine(self.expr(e));
                }
            }
            IrExprKind::PageNew { items, next_cursor } => {
                acc = acc.combine(self.expr(items));
                acc = acc.combine(self.expr(next_cursor));
            }
            IrExprKind::UnwrapGrounded { value }
            | IrExprKind::ResultOk { inner: value }
            | IrExprKind::ResultErr { inner: value }
            | IrExprKind::OptionSome { inner: value }
            | IrExprKind::TryPropagate { inner: value }
            | IrExprKind::TrustBoundary { inner: value } => {
                acc = acc.combine(self.expr(value));
            }
            IrExprKind::Ask { prompt, .. } => acc = acc.combine(self.expr(prompt)),
            IrExprKind::TryRetry { body, fallback, .. } => {
                acc = acc.combine(self.expr(body));
                if let Some(fallback) = fallback {
                    acc = acc.combine(self.expr(fallback));
                }
            }
            // Table operations change rows undo can restore; their
            // arguments are walked for what they call.
            IrExprKind::TableOp { args, .. } if self.strict => {
                for a in args {
                    acc = acc.combine(self.expr(a));
                }
            }
            // A fan-out's body and a lambda's run when the action runs. The
            // scheduling walk does not look inside them yet (filed on the
            // backend roadmap); undo must.
            IrExprKind::ParallelFor { iterable, limit, body, .. } if self.strict => {
                acc = acc.combine(self.expr(iterable));
                acc = acc.combine(self.expr(limit));
                acc = acc.combine(self.expr(body));
            }
            IrExprKind::Lambda { body, .. } if self.strict => acc = acc.combine(self.expr(body)),
            // Values, locals and declarations change nothing. Every other
            // form is one the walk does not follow.
            IrExprKind::Literal { .. } | IrExprKind::Local { .. } | IrExprKind::Decl { .. } | IrExprKind::OptionNone => {}
            IrExprKind::TableQuery { .. } => {}
            _ => acc = acc.combine(self.unseen()),
        }
        acc
    }

    fn block(&mut self, block: &IrBlock) -> ArmEffectProfile {
        let mut acc = ArmEffectProfile::zero();
        for stmt in &block.stmts {
            acc = acc.combine(self.stmt(stmt));
        }
        acc
    }

    fn stmt(&mut self, stmt: &IrStmt) -> ArmEffectProfile {
        match stmt {
            IrStmt::Let { value, .. } | IrStmt::Yield { value, .. } | IrStmt::Destructure { value, .. } | IrStmt::Assign { value, .. } => {
                self.expr(value)
            }
            IrStmt::Expr { expr, .. } => self.expr(expr),
            IrStmt::Return { value, .. } => value.as_ref().map(|e| self.expr(e)).unwrap_or_else(ArmEffectProfile::zero),
            IrStmt::If { cond, then_block, else_block, .. } => {
                // Worst-case: the more expensive branch (Max), plus the
                // condition. Reversibility ANDs both branches conservatively.
                let cond_p = self.expr(cond);
                let then_p = self.block(then_block);
                let else_p = else_block.as_ref().map(|b| self.block(b)).unwrap_or_else(ArmEffectProfile::zero);
                let branch = ArmEffectProfile { cost: then_p.cost.max(else_p.cost), reversible: then_p.reversible && else_p.reversible };
                cond_p.combine(branch)
            }
            IrStmt::For { iter, body, .. } => self.expr(iter).combine(self.block(body)),
            IrStmt::While { cond, body, .. } => self.expr(cond).combine(self.block(body)),
            IrStmt::Parallel { arms, .. } => {
                let mut acc = ArmEffectProfile::zero();
                for arm in arms {
                    acc = acc.combine(self.expr(&arm.call));
                }
                acc
            }
            IrStmt::Atomic { body, .. } if self.strict => self.block(body),
            IrStmt::Break { .. } | IrStmt::Continue { .. } | IrStmt::Pass { .. } | IrStmt::Dup { .. } | IrStmt::Drop { .. } | IrStmt::Approve { .. } => {
                ArmEffectProfile::zero()
            }
            _ => self.unseen(),
        }
    }
}
