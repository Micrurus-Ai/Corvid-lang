//! Untrusted values in native code (tainted methods TM-2).
//!
//! `Tainted<T>` is a compile-time mark: at run time the value is a `T`,
//! laid out and counted as one. The checker has already enforced what
//! untrusted content may not reach, so native code lowers an operator or a
//! built-in method on an untrusted value exactly as it lowers the same
//! operation on the plain type.
//!
//! Before this, the lowering matched operand types that did not include
//! the mark. `+` on untrusted text was refused by name, and a comparison
//! of untrusted text fell through to the integer path and compared the two
//! addresses, answering wrongly.

use corvid_ir::{IrExpr, IrExprKind};
use corvid_types::Type;

/// `expr` with the untrusted mark taken off its own type and its operands'
/// types, when it is an operator, a built-in method or an index that has one;
/// `None` for anything else. The operands themselves are unchanged: only
/// what the lowering reads to choose how to lower them.
///
/// The lowering and the native-ability scan both ask this, so they judge
/// the same expression.
pub fn untainted_operation(expr: &IrExpr) -> Option<IrExpr> {
    let marked = |operand: &IrExpr| matches!(operand.ty, Type::Tainted(_));
    let has_mark = match &expr.kind {
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => marked(left) || marked(right),
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => marked(operand),
        IrExprKind::BuiltinMethod { receiver, args, .. } => marked(receiver) || args.iter().any(marked),
        IrExprKind::Index { target, index } => marked(target) || marked(index),
        _ => return None,
    };
    if !has_mark && !matches!(expr.ty, Type::Tainted(_)) {
        return None;
    }
    let mut plain = expr.clone();
    plain.ty = expr.ty.untainted().clone();
    let unmark = |operand: &mut IrExpr| operand.ty = operand.ty.untainted().clone();
    match &mut plain.kind {
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            unmark(left);
            unmark(right);
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => unmark(operand),
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            unmark(receiver);
            args.iter_mut().for_each(unmark);
        }
        IrExprKind::Index { target, index } => {
            unmark(target);
            unmark(index);
        }
        _ => {}
    }
    Some(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::{BinaryOp, Span};
    use corvid_resolve::LocalId;

    fn local(ty: Type) -> IrExpr {
        IrExpr { kind: IrExprKind::Local { local_id: LocalId(0), name: "page".into() }, ty, span: Span::new(0, 0) }
    }

    #[test]
    fn an_operator_on_untrusted_text_is_lowered_as_on_text() {
        let tainted = |ty: Type| Type::Tainted(Box::new(ty));
        let compare = IrExpr {
            kind: IrExprKind::BinOp { op: BinaryOp::Eq, left: Box::new(local(tainted(Type::String))), right: Box::new(local(Type::String)) },
            ty: tainted(Type::Bool),
            span: Span::new(0, 0),
        };
        let plain = untainted_operation(&compare).expect("an operator with an untrusted operand");
        assert_eq!(plain.ty, Type::Bool);
        let IrExprKind::BinOp { left, right, .. } = &plain.kind else { panic!("still an operator") };
        assert_eq!((&left.ty, &right.ty), (&Type::String, &Type::String));
        // Nothing to take off: the plain form is not built twice.
        assert!(untainted_operation(&plain).is_none());
        assert!(untainted_operation(&local(tainted(Type::String))).is_none(), "a name is not an operation");
    }
}
