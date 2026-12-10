//! `Int` arithmetic, as every tier does it: checked, with a named fault.
//!
//! The interpreter runs a program's arithmetic through this, and the
//! checker evaluates constant arithmetic through it, so what the compiler
//! says a constant expression does is what running it does (calc Phase 3,
//! market readiness item 24). The native tier emits the same checks as
//! machine code and is held to the interpreter by the parity tests.

use crate::BinaryOp;

/// Why an `Int` operation has no result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntArithFault {
    /// The result does not fit in an `Int`.
    Overflow,
    DivisionByZero,
    ModuloByZero,
}

impl IntArithFault {
    /// The words a run stops with, and a compile error names.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Overflow => "integer overflow",
            Self::DivisionByZero => "division by zero",
            Self::ModuloByZero => "modulo by zero",
        }
    }
}

/// `a op b` for `+`, `-`, `*`, `/` and `%` on `Int`, or the fault. `None`
/// for an operator that is not `Int` arithmetic.
pub fn checked_int_arith(op: BinaryOp, a: i64, b: i64) -> Option<Result<i64, IntArithFault>> {
    use IntArithFault::*;
    Some(match op {
        BinaryOp::Add => a.checked_add(b).ok_or(Overflow),
        BinaryOp::Sub => a.checked_sub(b).ok_or(Overflow),
        BinaryOp::Mul => a.checked_mul(b).ok_or(Overflow),
        BinaryOp::Div if b == 0 => Err(DivisionByZero),
        BinaryOp::Div => a.checked_div(b).ok_or(Overflow),
        BinaryOp::Mod if b == 0 => Err(ModuloByZero),
        // The least `Int` modulo -1 is 0: the quotient overflows, the
        // remainder does not.
        BinaryOp::Mod => Ok(a.wrapping_rem(b)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_fault_is_named_and_the_edges_hold() {
        let run = |op, a, b| checked_int_arith(op, a, b).unwrap();
        assert_eq!(run(BinaryOp::Add, i64::MAX, 1), Err(IntArithFault::Overflow));
        assert_eq!(run(BinaryOp::Sub, i64::MIN, 1), Err(IntArithFault::Overflow));
        assert_eq!(run(BinaryOp::Mul, i64::MAX, 2), Err(IntArithFault::Overflow));
        assert_eq!(run(BinaryOp::Div, 1, 0), Err(IntArithFault::DivisionByZero));
        assert_eq!(run(BinaryOp::Div, i64::MIN, -1), Err(IntArithFault::Overflow));
        assert_eq!(run(BinaryOp::Mod, 1, 0), Err(IntArithFault::ModuloByZero));
        assert_eq!(run(BinaryOp::Mod, i64::MIN, -1), Ok(0));
        assert_eq!(run(BinaryOp::Add, i64::MAX - 1, 1), Ok(i64::MAX));
        assert_eq!(run(BinaryOp::Div, -7, 2), Ok(-3));
        assert_eq!(run(BinaryOp::Mod, -7, 2), Ok(-1));
        assert_eq!(checked_int_arith(BinaryOp::Eq, 1, 1), None);
    }
}
