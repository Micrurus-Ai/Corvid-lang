//! `Float` arithmetic written as constants, folded while checking
//! (`docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`).
//!
//! A `Float` operation whose answer is not a finite number stops the run.
//! When everything in it is written in the program (`1.0 / 0.0`,
//! `1e308 * 10.0`), or its divisor is a written zero (`total / 0.0`), it
//! stops every time it is reached, and the compiler says so. A warning,
//! not an error: these stops are new in 0.2.7, and a program that compiled
//! keeps compiling for the period `docs/stability.md` gives. The function
//! that decides is the interpreter's (`corvid_ast::checked_float_arith`).
//!
//! A constant here is a `Float` or `Int` literal, `-` or `+` before one,
//! and `+`, `-`, `*`, `/`, `%` between constants.

use super::constant_int::{constant_int, ConstantInt};
use super::Checker;
use crate::errors::{TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::{checked_float_arith, BinaryOp, Expr, Literal, Span, UnaryOp};

/// What a constant `Float` expression is worth.
enum ConstantFloat {
    /// Not a constant: something in it is known only when run.
    Unknown,
    Value(f64),
    /// Constant arithmetic that always stops. It is reported at the
    /// operator that stops, once.
    Faulted,
}

fn constant_float(expr: &Expr) -> ConstantFloat {
    use ConstantFloat::*;
    // An `Int` sub-expression is worked out as `Int` arithmetic, then
    // widened, as running it does.
    match constant_int(expr) {
        ConstantInt::Value(n) => return Value(n as f64),
        ConstantInt::Faulted => return Unknown,
        ConstantInt::Unknown => {}
    }
    match expr {
        Expr::Literal { value: Literal::Float { value, .. }, .. } => Value(*value),
        Expr::UnOp { op: UnaryOp::Pos, operand, .. } => constant_float(operand),
        Expr::UnOp { op: UnaryOp::Neg, operand, .. } => match constant_float(operand) {
            Value(x) => Value(-x),
            other => other,
        },
        Expr::BinOp { op, left, right, .. } => match (constant_float(left), constant_float(right)) {
            (Faulted, _) | (_, Faulted) => Faulted,
            (Value(a), Value(b)) => match checked_float_arith(*op, a, b) {
                Some(Ok(x)) => Value(x),
                Some(Err(_)) => Faulted,
                None => Unknown,
            },
            _ => Unknown,
        },
        _ => Unknown,
    }
}

impl<'a> Checker<'a> {
    /// `left op right` with a `Float` side that always stops when run is
    /// warned of here, naming the operation and why: both sides written
    /// in the program with no finite answer, or a divisor written as zero.
    pub(super) fn check_constant_float_arithmetic(&mut self, op: BinaryOp, left: &Expr, right: &Expr, left_ty: &Type, right_ty: &Type, operator: Span) {
        let arithmetic = matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod);
        let float = matches!((left_ty, right_ty), (Type::Float, Type::Float | Type::Int) | (Type::Int, Type::Float));
        if !arithmetic || !float {
            return;
        }
        let reason = match (constant_float(left), constant_float(right)) {
            (ConstantFloat::Value(a), ConstantFloat::Value(b)) => match checked_float_arith(op, a, b) {
                Some(Err(fault)) => fault.sentence(op, a, b),
                _ => return,
            },
            // An operand that already stops was reported at its own operator.
            (ConstantFloat::Faulted, _) | (_, ConstantFloat::Faulted) => return,
            (_, ConstantFloat::Value(b)) if b == 0.0 && matches!(op, BinaryOp::Div | BinaryOp::Mod) => {
                let what = if op == BinaryOp::Div { "division" } else { "modulo" };
                format!("{what} by zero: the divisor is written as `{}`", corvid_ast::float_arith::float_text(b))
            }
            _ => return,
        };
        self.warnings.push(TypeWarning::new(TypeWarningKind::FloatArithmeticAlwaysStops { reason }, operator));
    }
}
