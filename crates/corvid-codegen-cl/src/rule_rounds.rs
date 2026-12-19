//! Which compiled functions count a calc rule's rounds, and how
//! (`docs/proposals/calc-refinements.md`, "Native code, in detail").
//!
//! A rule runs with a budget of rounds, on the interpreter and in native
//! code alike: one round for each function body entered (a calc, a
//! lambda) and each pass of a loop, and one nested call for each call to a
//! calc. The interpreter counts the program as written. Native code runs a
//! rewritten program, so the counting follows what was written: a function
//! the compiler made for itself (a lifted `match` arm, the loop a `map` is
//! written out as) counts no round of its own, and a lambda written into
//! such a loop counts its round at each pass, where it would have been
//! called.
//!
//! Only the functions a rule can reach count anything, and only while a
//! rule runs (`corvid_runtime::ffi_bridge::rule_budget`), so the rest of
//! the program is compiled as before.

use corvid_ir::{IrExprKind, IrFile, IrStmt};
use corvid_resolve::DefId;
use std::collections::HashSet;

/// How the function being compiled counts a rule's rounds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Counting {
    /// No rule reaches it: it counts nothing.
    #[default]
    Not,
    /// A function the program declares, which a rule reaches: its body is
    /// a round, and each pass of its loops.
    Declared,
    /// A function the compiler made, which a rule reaches: only a loop
    /// with a lambda written into it counts, a round per pass.
    Compiled,
}

impl Counting {
    /// How `agent` counts, given the functions rules reach.
    pub fn of(agent: &corvid_ir::IrAgent, reached: &HashSet<DefId>) -> Self {
        if !reached.contains(&agent.id) {
            Self::Not
        } else if is_compiler_made(&agent.name) {
            Self::Compiled
        } else {
            Self::Declared
        }
    }

    /// Whether each pass of `stmt`, a loop in this function, is a round.
    pub fn counts_passes_of(self, stmt: &IrStmt) -> bool {
        match self {
            Self::Not => false,
            Self::Declared => true,
            Self::Compiled => crate::list_transform_loop::writes_a_lambda_in(stmt),
        }
    }
}

/// Whether a call to the function named `callee` is a call to a calc the
/// program declares, which counts toward a rule's nesting.
pub fn is_counted_call(callee: &str) -> bool {
    !is_compiler_made(callee)
}

/// A function the compiler made for itself: every such name starts with
/// `__corvid_`, which no declared name may.
fn is_compiler_made(name: &str) -> bool {
    name.starts_with("__corvid_")
}

/// Every function a calc rule of `ir` can reach: each rule's calc, and
/// whatever it calls or takes as a value, however deep.
pub fn reached_by_rules(ir: &IrFile) -> HashSet<DefId> {
    let mut reached = HashSet::new();
    let mut pending: Vec<DefId> = Vec::new();
    for ty in &ir.types {
        let fields = ty.fields.iter().chain(ty.variants.iter().flat_map(|variant| variant.fields.iter()));
        for field in fields {
            if let Some(id) = field.refinement.as_ref().and_then(|refinement| refinement.calc()).and_then(|rule| rule.def_id) {
                pending.push(DefId(id));
            }
        }
    }
    while let Some(id) = pending.pop() {
        if !reached.insert(id) {
            continue;
        }
        let Some(agent) = ir.agents.iter().find(|agent| agent.id == id) else { continue };
        corvid_ir::for_each_agent_expr(agent, &mut |expr| match &expr.kind {
            IrExprKind::Call { kind: corvid_ir::IrCallKind::Agent { def_id }, .. } | IrExprKind::Decl { def_id, .. } => {
                pending.push(*def_id);
            }
            _ => {}
        });
    }
    reached
}
