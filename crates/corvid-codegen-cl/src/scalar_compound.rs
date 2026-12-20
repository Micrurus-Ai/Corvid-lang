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
//!
//! A record's field of such a type is rewritten the same way:
//! `bill.amount += price` becomes `bill.amount = bill.amount + price`, a
//! field assignment native code runs, which releases the field's old
//! value and holds the field's rule on the new one.

use corvid_ir::{IrBlock, IrExpr, IrExprKind, IrFile, IrPathSeg, IrStmt, IrType};
use corvid_types::Type;

/// Whether `stmt` is a compound assignment this module rewrites: a local
/// of a text-held scalar type or a grounded number, with no field or index
/// path.
pub fn native_scalar_compound(stmt: &IrStmt) -> bool {
    matches!(stmt, IrStmt::Assign { root_ty, path, op: Some(_), .. }
        if path.is_empty()
            && (crate::grounded_scalar(root_ty) || crate::text_scalar::is_text_scalar(crate::text_scalar::scalar_of(root_ty))))
}

/// Whether `stmt` is a compound assignment to a record's field (or a
/// field of a field) whose operand is a text-held scalar, which this
/// module rewrites as the field assignment it means. The checker has
/// already made the field's type and the operand's agree.
pub fn native_field_compound(stmt: &IrStmt) -> bool {
    matches!(stmt, IrStmt::Assign { root_ty: Type::Struct(_), path, op: Some(_), value, .. }
        if !path.is_empty()
            && path.iter().all(|part| matches!(part, IrPathSeg::Field(_)))
            && crate::text_scalar::is_text_scalar(crate::text_scalar::scalar_of(&value.ty)))
}

/// Rewrite every scalar compound assignment in `ir` as its rebinding.
pub(crate) fn rewrite_scalar_compound_assignments(ir: &mut IrFile) {
    let types = ir.types.clone();
    for agent in &mut ir.agents {
        rewrite_block(&mut agent.body, agent.wrapping_arithmetic, &types);
    }
}

/// `wrapping` is the agent's `@wrapping`: its integer operators wrap, so
/// the operator a grounded `Int`'s `+=` becomes wraps too.
fn rewrite_block(block: &mut IrBlock, wrapping: bool, types: &[IrType]) {
    for stmt in &mut block.stmts {
        match stmt {
            IrStmt::If { then_block, else_block, .. } => {
                rewrite_block(then_block, wrapping, types);
                if let Some(else_block) = else_block {
                    rewrite_block(else_block, wrapping, types);
                }
            }
            IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => rewrite_block(body, wrapping, types),
            _ if native_field_compound(stmt) => {
                let IrStmt::Assign { local_id, root_ty, name, path, op, value, span } = stmt else {
                    unreachable!("checked by native_field_compound")
                };
                let mut current = IrExpr { kind: IrExprKind::Local { local_id: *local_id, name: name.clone() }, ty: root_ty.clone(), span: *span };
                for part in path.iter() {
                    let IrPathSeg::Field(field) = part else { unreachable!("checked by native_field_compound") };
                    let ty = field_type(types, &current.ty, field).unwrap_or_else(|| panic!("the checker found the field `{field}`"));
                    current = IrExpr { kind: IrExprKind::FieldAccess { target: Box::new(current), field: field.clone() }, ty, span: *span };
                }
                let ty = current.ty.clone();
                let combined = IrExpr {
                    kind: IrExprKind::BinOp { op: op.take().expect("a compound operator"), left: Box::new(current), right: Box::new(value.clone()) },
                    ty,
                    span: *span,
                };
                *value = combined;
            }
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

/// The type of `field` on the record type `owner`.
fn field_type(types: &[IrType], owner: &Type, field: &str) -> Option<Type> {
    let Type::Struct(id) = owner else { return None };
    types.iter().find(|ty| ty.id == *id)?.fields.iter().find(|f| f.name == field).map(|f| f.ty.clone())
}
