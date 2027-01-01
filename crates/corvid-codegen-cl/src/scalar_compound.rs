//! Compound assignment on a local of a text-held scalar type (`Decimal`,
//! `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale`),
//! on text itself (`said += line`), or on a grounded number (grounded methods GM-4a), whose `+` makes a new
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
//! `bill.amount += price` becomes `value = price` then
//! `bill.amount = bill.amount + value`, a field assignment native code
//! runs, which releases the field's old value and holds the field's rule
//! on the new one. The right side is run first, into a local of its own,
//! because the interpreter reads the field only after it: an agent the
//! right side calls may change the same record (`bill.amount +=
//! bump(bill)`), and the field read must see that change.

use corvid_ir::{IrBlock, IrExpr, IrExprKind, IrFile, IrPathSeg, IrStmt, IrType};
use corvid_resolve::LocalId;
use corvid_types::Type;

/// Whether `stmt` is a compound assignment this module rewrites: a local
/// of a text-held scalar type, of text or a grounded number, with no field
/// or index path.
pub fn native_scalar_compound(stmt: &IrStmt) -> bool {
    matches!(stmt, IrStmt::Assign { root_ty, path, op: Some(_), .. }
        if path.is_empty()
            && (crate::grounded_scalar(root_ty) || rebinds(root_ty)))
}

/// Whether an operator on `ty` makes a new counted value, so that
/// `x += y` is the rebinding `x = x + y`: a text-held scalar, or text.
fn rebinds(ty: &Type) -> bool {
    let held = crate::text_scalar::scalar_of(ty);
    matches!(held, Type::String) || crate::text_scalar::is_text_scalar(held)
}

/// Whether `stmt` is a compound assignment to a record's field (or a
/// field of a field) whose operand is a text-held scalar or text, which this
/// module rewrites as the field assignment it means. The checker has
/// already made the field's type and the operand's agree.
pub fn native_field_compound(stmt: &IrStmt) -> bool {
    matches!(stmt, IrStmt::Assign { root_ty: Type::Struct(_), path, op: Some(_), value, .. }
        if !path.is_empty()
            && path.iter().all(|part| matches!(part, IrPathSeg::Field(_)))
            && rebinds(&value.ty))
}

/// Rewrite every scalar compound assignment in `ir` as its rebinding.
pub(crate) fn rewrite_scalar_compound_assignments(ir: &mut IrFile) {
    let types = ir.types.clone();
    for agent in &mut ir.agents {
        let mut next = crate::dup_drop::next_local_id(agent);
        rewrite_block(&mut agent.body, agent.wrapping_arithmetic, &types, &mut next);
    }
}

/// `wrapping` is the agent's `@wrapping`: its integer operators wrap, so
/// the operator a grounded `Int`'s `+=` becomes wraps too.
/// `next` is the first local id no statement of the agent uses yet.
fn rewrite_block(block: &mut IrBlock, wrapping: bool, types: &[IrType], next: &mut u32) {
    let mut stmts = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        let (field, scalar) = (native_field_compound(&stmt), native_scalar_compound(&stmt));
        let mut replacement = None;
        match &mut stmt {
            IrStmt::If { then_block, else_block, .. } => {
                rewrite_block(then_block, wrapping, types, next);
                if let Some(else_block) = else_block {
                    rewrite_block(else_block, wrapping, types, next);
                }
            }
            IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => rewrite_block(body, wrapping, types, next),
            _ if field => {
                let IrStmt::Assign { local_id, root_ty, name, path, op, value, span } = &mut stmt else {
                    unreachable!("checked by native_field_compound")
                };
                // The right side first, into a local of its own.
                let held = LocalId(*next);
                *next += 1;
                let held_name = format!("__compound_value_{}", held.0);
                stmts.push(IrStmt::Let { local_id: held, name: held_name.clone(), ty: value.ty.clone(), value: value.clone(), span: *span });
                let right = IrExpr { kind: IrExprKind::Local { local_id: held, name: held_name }, ty: value.ty.clone(), span: *span };
                let mut current = IrExpr { kind: IrExprKind::Local { local_id: *local_id, name: name.clone() }, ty: root_ty.clone(), span: *span };
                for part in path.iter() {
                    let IrPathSeg::Field(field) = part else { unreachable!("checked by native_field_compound") };
                    let ty = field_type(types, &current.ty, field).unwrap_or_else(|| panic!("the checker found the field `{field}`"));
                    current = IrExpr { kind: IrExprKind::FieldAccess { target: Box::new(current), field: field.clone() }, ty, span: *span };
                }
                let ty = current.ty.clone();
                let combined = IrExpr {
                    kind: IrExprKind::BinOp { op: op.take().expect("a compound operator"), left: Box::new(current), right: Box::new(right) },
                    ty,
                    span: *span,
                };
                *value = combined;
            }
            _ if scalar => {
                let IrStmt::Assign { local_id, root_ty, name, op: Some(op), value, span, .. } = &mut stmt else {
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
                replacement = Some(IrStmt::Let { local_id: *local_id, name: name.clone(), ty: root_ty.clone(), value: combined, span: *span });
            }
            _ => {}
        }
        stmts.push(replacement.unwrap_or(stmt));
    }
    block.stmts = stmts;
}

/// The type of `field` on the record type `owner`.
pub(crate) fn field_type(types: &[IrType], owner: &Type, field: &str) -> Option<Type> {
    let Type::Struct(id) = owner else { return None };
    types.iter().find(|ty| ty.id == *id)?.fields.iter().find(|f| f.name == field).map(|f| f.ty.clone())
}
