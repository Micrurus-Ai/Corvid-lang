//! An assignment whose path goes through fields and indexes together,
//! `bill.rows[0] = 4` or `orders[i].paid = true`.
//!
//! Native code assigns to a field reached by fields, and to an item reached
//! by indexes. A path of both is rewritten before ownership analysis into
//! what it means: each index and then the value into a local of its own, the
//! record, list or map that holds the last step read into another, and one
//! step assigned in that. The container is shared and not copied, so every
//! name for it sees the change, and the order is the interpreter's: indexes
//! from left to right, the value, and only then the path, since either may
//! change what the path goes through.
//!
//! No path goes on from a map's value: reading a map gives an `Option`, and
//! the checker refuses `by_name["ana"].age = 4` (`E0204`).

use corvid_ir::{IrBlock, IrExpr, IrExprKind, IrFile, IrPathSeg, IrStmt, IrType};
use corvid_resolve::LocalId;
use corvid_types::Type;

/// Rewrite every assignment of a mixed path in `ir`.
pub(crate) fn rewrite_mixed_places(ir: &mut IrFile) {
    let types = ir.types.clone();
    for agent in &mut ir.agents {
        let mut next = crate::dup_drop::next_local_id(agent);
        rewrite_block(&mut agent.body, &types, &mut next);
    }
}

fn rewrite_block(block: &mut IrBlock, types: &[IrType], next: &mut u32) {
    let mut stmts = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        match &mut stmt {
            IrStmt::If { then_block, else_block, .. } => {
                rewrite_block(then_block, types, next);
                if let Some(else_block) = else_block {
                    rewrite_block(else_block, types, next);
                }
            }
            IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => rewrite_block(body, types, next),
            _ => {}
        }
        match in_steps(&stmt, types, next) {
            Some(steps) => stmts.extend(steps),
            None => stmts.push(stmt),
        }
    }
    block.stmts = stmts;
}

/// The statements a mixed path's assignment means, or `None` when `stmt` is
/// not one or goes through what this does not read.
fn in_steps(stmt: &IrStmt, types: &[IrType], next: &mut u32) -> Option<Vec<IrStmt>> {
    let IrStmt::Assign { local_id, root_ty, name, path, op, value, span } = stmt else { return None };
    let fields = path.iter().filter(|part| matches!(part, IrPathSeg::Field(_))).count();
    if fields == 0 || fields == path.len() {
        return None;
    }
    let (last, through) = path.split_last()?;
    // The type of what each step but the last is read from, checked before
    // any local is made.
    let mut ty = root_ty.clone();
    for part in through {
        ty = match part {
            IrPathSeg::Field(field) => crate::scalar_compound::field_type(types, &ty, field)?,
            IrPathSeg::Index(index) if index.ty == Type::Int => match ty {
                Type::List(item) => *item,
                _ => return None,
            },
            IrPathSeg::Index(_) => return None,
        };
    }

    let mut steps = Vec::new();
    let mut keep = |what: &str, value: IrExpr| {
        let local_id = LocalId(*next);
        *next += 1;
        let name = format!("__place_{what}_{}", local_id.0);
        let ty = value.ty.clone();
        steps.push(IrStmt::Let { local_id, name: name.clone(), ty: ty.clone(), value, span: *span });
        IrExpr { kind: IrExprKind::Local { local_id, name }, ty, span: *span }
    };
    let mut chosen = |part: &IrPathSeg| match part {
        IrPathSeg::Field(field) => IrPathSeg::Field(field.clone()),
        IrPathSeg::Index(index) => IrPathSeg::Index(keep("index", index.clone())),
    };
    let through: Vec<IrPathSeg> = through.iter().map(&mut chosen).collect();
    let last = chosen(last);
    let value = keep("value", value.clone());

    let mut container = IrExpr { kind: IrExprKind::Local { local_id: *local_id, name: name.clone() }, ty: root_ty.clone(), span: *span };
    for part in through {
        let target = Box::new(container);
        let (kind, ty) = match part {
            IrPathSeg::Field(field) => {
                let ty = crate::scalar_compound::field_type(types, &target.ty, &field)?;
                (IrExprKind::FieldAccess { target, field }, ty)
            }
            IrPathSeg::Index(index) => {
                let Type::List(item) = target.ty.clone() else { return None };
                (IrExprKind::Index { target, index: Box::new(index) }, *item)
            }
        };
        container = IrExpr { kind, ty, span: *span };
    }
    let IrExpr { kind: IrExprKind::Local { local_id, name }, ty: root_ty, .. } = keep("holder", container) else { unreachable!("`keep` answers a local") };
    steps.push(IrStmt::Assign { local_id, root_ty, name, path: vec![last], op: *op, value, span: *span });
    Some(steps)
}
