//! `Int` arithmetic written as constants, evaluated while checking
//! (calc Phase 3, first slice; market readiness item 24).
//!
//! `9223372036854775807 + 1` and `total / 0` were found only when the
//! line ran. Arithmetic whose operands are all written in the program is
//! evaluated here, by the function the interpreter runs
//! (`corvid_ast::checked_int_arith`), and one that can never succeed is a
//! compile error. The value is also what a refinement is checked against,
//! so `Search("dune", 20 + 40)` is held to `between(1, 50)` like `60`.
//!
//! A constant here is an `Int` literal, `-` or `+` before one, and `+`,
//! `-`, `*`, `/`, `%` between constants. Names and calls are not followed
//! yet; evaluating a `calc` on constant arguments is the next slice.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{checked_int_arith, BinaryOp, Expr, Literal, Span, UnaryOp};

/// What a constant expression is worth.
pub(super) enum ConstantInt {
    /// Not a constant: something in it is known only when run.
    Unknown,
    Value(i64),
    /// Constant arithmetic that can never succeed. It is reported at the
    /// operator that fails, once, so nothing built on it is evaluated.
    Faulted,
}

/// The `Int` an expression is, when everything in it is written in the
/// program.
pub(super) fn constant_int(expr: &Expr) -> ConstantInt {
    use ConstantInt::*;
    match expr {
        Expr::Literal { value: Literal::Int(n), .. } => Value(*n),
        Expr::UnOp { op: UnaryOp::Pos, operand, .. } => constant_int(operand),
        Expr::UnOp { op: UnaryOp::Neg, operand, .. } => match constant_int(operand) {
            Value(n) => n.checked_neg().map_or(Faulted, Value),
            other => other,
        },
        Expr::BinOp { op, left, right, .. } => match (constant_int(left), constant_int(right)) {
            (Faulted, _) | (_, Faulted) => Faulted,
            (Value(a), Value(b)) => match checked_int_arith(*op, a, b) {
                Some(Ok(n)) => Value(n),
                Some(Err(_)) => Faulted,
                None => Unknown,
            },
            _ => Unknown,
        },
        _ => Unknown,
    }
}

impl<'a> Checker<'a> {
    /// `left op right` on two `Int` constants that can never succeed is
    /// refused here, naming the values and the fault. An operand that
    /// already faulted was reported at its own operator. In an `@wrapping`
    /// agent `+`, `-` and `*` wrap and are left alone; division and
    /// remainder still fault there, as they do when run.
    pub(super) fn check_constant_int_arithmetic(&mut self, op: BinaryOp, left: &Expr, right: &Expr, left_ty: &Type, right_ty: &Type, operator: Span) {
        let wraps = self.wrapping_arithmetic && matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul);
        if wraps || !matches!((left_ty, right_ty), (Type::Int, Type::Int)) {
            return;
        }
        let (ConstantInt::Value(a), ConstantInt::Value(b)) = (constant_int(left), constant_int(right)) else { return };
        if let Some(Err(fault)) = checked_int_arith(op, a, b) {
            self.errors.push(TypeError::new(
                TypeErrorKind::ConstantArithmeticFault { left: a, operator: symbol(op), right: b, fault },
                operator,
            ));
        }
    }
}

fn symbol(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        // Only arithmetic reaches here: `checked_int_arith` gave a fault.
        _ => "?",
    }
}
