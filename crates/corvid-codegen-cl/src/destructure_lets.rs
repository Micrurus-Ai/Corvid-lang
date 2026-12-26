//! A destructuring statement, as the bindings native code already runs.
//!
//! `Decision { refund, cost: Money { amount, .. }, .. } = decision` binds
//! each name to a path of field reads from the value: `refund` is
//! `decision.refund`, `amount` is `decision.cost.amount`. The checker
//! holds a destructuring pattern to names, `_`, `name @ pattern` and
//! record patterns of those, and the front end records each name's path
//! with the type the checker gave every read
//! (`IrStmt::Destructure::bindings`).
//!
//! So before any other pass the statement becomes the value bound once to
//! a fresh local, then one `let` per name reading its path from that
//! local. Ownership, the renaming of a name bound again with another type
//! (`retyped_locals`) and lowering then treat each name as they treat
//! `refund = decision.refund`. No field's type is worked out here: each
//! comes from the checker, so a field of a grounded record is read
//! grounded exactly as the interpreter binds it.

use corvid_ir::{IrBlock, IrExpr, IrExprKind, IrFile, IrStmt};
use corvid_resolve::LocalId;

/// `ir` with its destructuring statements rewritten, or `None` when it has
/// none. The build check judges this program, so it judges what native
/// code lowers.
pub fn expanded(ir: &IrFile) -> Option<IrFile> {
    ir.agents.iter().any(|agent| block_destructures(&agent.body)).then(|| {
        let mut expanded = ir.clone();
        expand(&mut expanded);
        expanded
    })
}

/// Rewrite every destructuring statement in `ir`'s agents into plain
/// bindings. A program with none is left as it is.
pub fn expand(ir: &mut IrFile) {
    if !ir.agents.iter().any(|agent| block_destructures(&agent.body)) {
        return;
    }
    let mut next = crate::retyped_locals::first_unused_local(ir);
    for agent in &mut ir.agents {
        expand_block(&mut agent.body, &mut next);
    }
}

fn block_destructures(block: &IrBlock) -> bool {
    block.stmts.iter().any(|stmt| match stmt {
        IrStmt::Destructure { .. } => true,
        IrStmt::If { then_block, else_block, .. } => block_destructures(then_block) || else_block.as_ref().is_some_and(block_destructures),
        IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => block_destructures(body),
        _ => false,
    })
}

fn expand_block(block: &mut IrBlock, next: &mut u32) {
    let stmts = std::mem::take(&mut block.stmts);
    for mut stmt in stmts {
        match &mut stmt {
            IrStmt::If { then_block, else_block, .. } => {
                expand_block(then_block, next);
                if let Some(else_block) = else_block {
                    expand_block(else_block, next);
                }
            }
            IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => expand_block(body, next),
            _ => {}
        }
        match stmt {
            IrStmt::Destructure { value, bindings, span, .. } => {
                let held = LocalId(*next);
                *next += 1;
                let held_ty = value.ty.clone();
                block.stmts.push(IrStmt::Let { local_id: held, name: "destructured".into(), ty: held_ty.clone(), value, span });
                for binding in bindings {
                    let mut read = IrExpr { kind: IrExprKind::Local { local_id: held, name: "destructured".into() }, ty: held_ty.clone(), span };
                    for step in binding.path {
                        read = IrExpr { kind: IrExprKind::FieldAccess { target: Box::new(read), field: step.field }, ty: step.ty, span };
                    }
                    block.stmts.push(IrStmt::Let { local_id: binding.local_id, name: binding.name, ty: binding.ty, value: read, span });
                }
            }
            other => block.stmts.push(other),
        }
    }
}
