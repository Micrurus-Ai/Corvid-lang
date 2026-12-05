//! Compound assignment on a local of a text-held scalar type (`Decimal`,
//! `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale`),
//! or on a grounded number (grounded methods GM-4a), whose `+` makes a new
//! grounded number carrying both operands' sources.
//!
//! `total += line.price` on a `Decimal` local means exactly
//! `total = total + line.price`, and that rebinding is native already:
//! the operator is one runtime call, and the rebinding releases the old
//! value through the path every reassignment of a reference-counted local
//! takes. So the code generator rewrites the one into the other once,
//! before ownership analysis, and the analysis and lowering both see a
//! form they already handle. The checker has already refused what the
//! interpreter refuses (`total /= 3` without a rounding mode, mixing
//! `Decimal` and `Float`).

use corvid_ir::{IrBlock, IrExpr, IrExprKind, IrFile, IrStmt};

/// Whether `stmt` is a compound assignment this module rewrites: a local
/// of a text-held scalar type or a grounded number, with no field or index
/// path.
pub fn native_scalar_compound(stmt: &IrStmt) -> bool {
    matches!(stmt, IrStmt::Assign { root_ty, path, op: Some(_), .. }
        if path.is_empty()
            && (crate::grounded_scalar(root_ty) || crate::text_scalar::is_text_scalar(crate::text_scalar::scalar_of(root_ty))))
}

/// Rewrite every scalar compound assignment in `ir` as its rebinding.
pub(crate) fn rewrite_scalar_compound_assignments(ir: &mut IrFile) {
    for agent in &mut ir.agents {
        rewrite_block(&mut agent.body, agent.wrapping_arithmetic);
    }
}

/// `wrapping` is the agent's `@wrapping`: its integer operators wrap, so
/// the operator a grounded `Int`'s `+=` becomes wraps too.
fn rewrite_block(block: &mut IrBlock, wrapping: bool) {
    for stmt in &mut block.stmts {
        match stmt {
            IrStmt::If { then_block, else_block, .. } => {
                rewrite_block(then_block, wrapping);
                if let Some(else_block) = else_block {
                    rewrite_block(else_block, wrapping);
                }
            }
            IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => rewrite_block(body, wrapping),
            _ if native_scalar_compound(stmt) => {
                let IrStmt::Assign { local_id, root_ty, name, op: Some(op), value, span, .. } = stmt else {
                    unreachable!("checked by native_scalar_compound")
                };
                let current = IrExpr { kind: IrExprKind::Local { local_id: *local_id, name: name.clone() }, ty: root_ty.clone(), span: *span };
                let (left, right) = (Box::new(current), Box::new(value.clone()));
                let kind = if wrapping && crate::grounded_scalar(root_ty) {
                    IrExprKind::WrappingBinOp { op: *op, left, right }
                } else {
                    IrExprKind::BinOp { op: *op, left, right }
                };
                let combined = IrExpr {
                    kind,
                    ty: root_ty.clone(),
                    span: *span,
                };
                *stmt = IrStmt::Let { local_id: *local_id, name: name.clone(), ty: root_ty.clone(), value: combined, span: *span };
            }
            _ => {}
        }
    }
}
