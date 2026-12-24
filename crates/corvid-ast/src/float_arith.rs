//! `Float` arithmetic, as every tier does it: the IEEE answer when it is a
//! finite number, and a named fault when it is not.
//!
//! A `Float` in a Corvid program is always finite: text never reads as NaN
//! or an infinity, JSON cannot carry one, and a literal past the largest
//! `Float` is refused. So from finite operands `+`, `-`, `*` and `/` can
//! only overflow, `/` and `%` can only fail by a zero divisor, and nothing
//! else can go wrong. The interpreter runs a program's `Float` arithmetic
//! through [`checked_float_arith`], a built program calls
//! [`FloatArithFault::sentence`] when its check after an operation fails,
//! and the checker folds constant `Float` arithmetic with the same
//! function, so the three cannot disagree
//! (`docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`).

use crate::BinaryOp;

/// Why a `Float` operation has no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatArithFault {
    /// The answer is past the largest `Float`.
    Overflow,
    DivisionByZero,
    ModuloByZero,
    /// An operand is already NaN or an infinity. A program cannot make
    /// one; a host that calls a built library with one can.
    NotFinite,
}

/// The largest `Float`, as a sentence writes it.
pub const LARGEST_FLOAT_TEXT: &str = "1.7976931348623157e308";

/// `a op b` for `+`, `-`, `*`, `/` and `%` on `Float`, or the fault.
/// `None` for an operator that is not arithmetic. Every finite answer is
/// the IEEE answer, bit for bit; `%` is the exact remainder, with the sign
/// of `a`.
pub fn checked_float_arith(op: BinaryOp, a: f64, b: f64) -> Option<Result<f64, FloatArithFault>> {
    let answer = match op {
        BinaryOp::Add => a + b,
        BinaryOp::Sub => a - b,
        BinaryOp::Mul => a * b,
        BinaryOp::Div => a / b,
        BinaryOp::Mod => a % b,
        _ => return None,
    };
    Some(if answer.is_finite() { Ok(answer) } else { Err(FloatArithFault::of(op, a, b)) })
}

impl FloatArithFault {
    /// Why `a op b` has no finite answer, given that it has none.
    pub fn of(op: BinaryOp, a: f64, b: f64) -> FloatArithFault {
        if !a.is_finite() || !b.is_finite() {
            FloatArithFault::NotFinite
        } else if b == 0.0 && op == BinaryOp::Div {
            FloatArithFault::DivisionByZero
        } else if b == 0.0 && op == BinaryOp::Mod {
            FloatArithFault::ModuloByZero
        } else {
            FloatArithFault::Overflow
        }
    }

    /// The words a run stops with, naming the operation and its values:
    /// ``division by zero: `1.0 / 0.0` ``. The first words are `Int`'s.
    pub fn sentence(self, op: BinaryOp, a: f64, b: f64) -> String {
        let written = format!("`{} {} {}`", float_text(a), symbol(op), operand_text(b));
        match self {
            FloatArithFault::Overflow => {
                format!("Float overflow: {written} does not fit in a Float (the largest is {LARGEST_FLOAT_TEXT})")
            }
            FloatArithFault::DivisionByZero => format!("division by zero: {written}"),
            FloatArithFault::ModuloByZero => format!("modulo by zero: {written}"),
            FloatArithFault::NotFinite => format!("a Float that is not a finite number: {written}"),
        }
    }
}

/// The number a built program passes for `op` when its check fails, and
/// back: the one numbering the code generator and the runtime share.
pub fn op_code(op: BinaryOp) -> i64 {
    match op {
        BinaryOp::Add => 0,
        BinaryOp::Sub => 1,
        BinaryOp::Mul => 2,
        BinaryOp::Div => 3,
        BinaryOp::Mod => 4,
        _ => -1,
    }
}

/// The operator [`op_code`] numbered `code`.
pub fn op_of_code(code: i64) -> Option<BinaryOp> {
    [BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul, BinaryOp::Div, BinaryOp::Mod]
        .into_iter()
        .find(|op| op_code(*op) == code)
}

/// The operator's symbol, as the source writes it.
pub fn symbol(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        _ => "?",
    }
}

/// A `Float` as a sentence about arithmetic shows it: its shortest form
/// that reads back as the same number, always with a point or an exponent
/// (`10.0`, `0.1`, `1e308`). `to_string()` writes `1e308` as 309 digits.
pub fn float_text(value: f64) -> String {
    format!("{value:?}")
}

/// [`float_text`], in parentheses when negative, for a value that follows
/// an operator or carries a method: `5.0 - (-1.0)`, `(-1.0).pow(0.5)`.
pub fn operand_text(value: f64) -> String {
    if value.is_sign_negative() && value.is_finite() {
        format!("({})", float_text(value))
    } else {
        float_text(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_finite_answer_is_the_ieee_answer() {
        let run = |op, a, b| checked_float_arith(op, a, b).unwrap();
        assert_eq!(run(BinaryOp::Add, 0.1, 0.2), Ok(0.1 + 0.2));
        assert_eq!(run(BinaryOp::Div, 1.0, 3.0), Ok(1.0 / 3.0));
        assert_eq!(run(BinaryOp::Mod, 1e17, 3.0), Ok(1.0));
        assert_eq!(run(BinaryOp::Mod, -7.5, 2.0), Ok(-1.5));
        assert_eq!(run(BinaryOp::Mul, 1e-200, 1e-200), Ok(0.0), "a result that rounds to zero is rounding, not a fault");
        assert_eq!(run(BinaryOp::Sub, -1e308, 1e308), Err(FloatArithFault::Overflow), "negative numbers overflow the same way");
        assert_eq!(checked_float_arith(BinaryOp::Eq, 1.0, 1.0), None);
    }

    #[test]
    fn each_fault_is_named() {
        let run = |op, a, b| checked_float_arith(op, a, b).unwrap();
        assert_eq!(run(BinaryOp::Mul, 1e308, 10.0), Err(FloatArithFault::Overflow));
        assert_eq!(run(BinaryOp::Div, 1e308, 1e-10), Err(FloatArithFault::Overflow));
        assert_eq!(run(BinaryOp::Div, 1.0, 0.0), Err(FloatArithFault::DivisionByZero));
        assert_eq!(run(BinaryOp::Div, 0.0, 0.0), Err(FloatArithFault::DivisionByZero));
        assert_eq!(run(BinaryOp::Div, -1.0, -0.0), Err(FloatArithFault::DivisionByZero));
        assert_eq!(run(BinaryOp::Mod, 5.5, 0.0), Err(FloatArithFault::ModuloByZero));
        assert_eq!(run(BinaryOp::Add, f64::NAN, 1.0), Err(FloatArithFault::NotFinite));
    }

    #[test]
    fn the_sentences_name_the_operation_and_its_values() {
        let said = |op, a, b| FloatArithFault::of(op, a, b).sentence(op, a, b);
        assert_eq!(
            said(BinaryOp::Mul, 1e308, 10.0),
            "Float overflow: `1e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)"
        );
        assert_eq!(said(BinaryOp::Div, 1.0, 0.0), "division by zero: `1.0 / 0.0`");
        assert_eq!(said(BinaryOp::Mod, 5.5, 0.0), "modulo by zero: `5.5 % 0.0`");
        assert_eq!(said(BinaryOp::Div, 3.0, -0.0), "division by zero: `3.0 / (-0.0)`");
        assert_eq!(said(BinaryOp::Add, f64::NAN, 1.0), "a Float that is not a finite number: `NaN + 1.0`");
        assert_eq!(format!("{:?}", f64::MAX), LARGEST_FLOAT_TEXT);
    }
}
