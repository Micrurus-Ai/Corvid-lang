//! The number methods whose answer is more than one machine instruction:
//! what `min` and `max` give on two `Float`s, and the four methods that can
//! stop the program, with the sentence each stops with. The interpreter
//! and a built program both call these, so they agree on every value and
//! say the same sentence.

use corvid_ast::float_arith::{float_text, operand_text};

pub fn float_min(left: f64, right: f64) -> f64 {
    left.min(right)
}

pub fn float_max(left: f64, right: f64) -> f64 {
    left.max(right)
}

/// `base.pow(exponent)` on a `Float`: the answer when it is a finite
/// number. A negative base to a fractional power has no real answer, zero
/// to a negative power divides by zero, and an answer past the largest
/// `Float` does not fit; a NaN or an infinity in their place would spread
/// through everything computed from it.
pub fn float_pow(base: f64, exponent: f64) -> Result<f64, String> {
    let answer = base.powf(exponent);
    if answer.is_finite() {
        return Ok(answer);
    }
    let call = format!("`{}.pow({})`", operand_text(base), float_text(exponent));
    Err(if !base.is_finite() || !exponent.is_finite() {
        format!("a Float that is not a finite number: {call}")
    } else if answer.is_nan() {
        format!("pow() of a negative number to a fractional power has no real answer: {call}")
    } else if base == 0.0 {
        format!("pow() of zero to a negative power is division by zero: {call}")
    } else {
        format!("pow() overflows: {call} does not fit in a Float")
    })
}

/// `a % b` on two `Float`s, unchecked: the exact remainder, with the sign
/// of `a` (C's `fmod`). Cranelift has no remainder instruction, and
/// computing it as `a - trunc(a / b) * b` rounds the quotient first, so a
/// built program calls this, then checks the answer as it checks every
/// `Float` operation's. The interpreter's `%` is
/// [`corvid_ast::checked_float_arith`], held equal to this by a test.
pub fn float_rem(dividend: f64, divisor: f64) -> f64 {
    dividend % divisor
}

/// `n.abs()` on an `Int`: the smallest `Int` has no positive twin.
pub fn int_abs(n: i64) -> Result<i64, String> {
    n.checked_abs().ok_or_else(|| "abs() overflows on the minimum Int".to_owned())
}

/// `base.pow(exponent)` on an `Int`: a negative exponent has no whole
/// answer, and an answer past the `Int` range does not fit.
pub fn int_pow(base: i64, exponent: i64) -> Result<i64, String> {
    if exponent < 0 {
        return Err("pow() with a negative exponent — use to_float().pow(...) for roots".to_owned());
    }
    u32::try_from(exponent)
        .ok()
        .and_then(|exponent| base.checked_pow(exponent))
        .ok_or_else(|| format!("pow() overflows: {base}^{exponent} does not fit in Int"))
}

/// `x.sqrt()` on a `Float`: a negative number has no real root, and a NaN
/// in its place would spread through everything computed from it.
pub fn float_sqrt(x: f64) -> Result<f64, String> {
    if x < 0.0 {
        return Err(format!("sqrt() of a negative number ({x}) — a silent NaN would poison downstream arithmetic"));
    }
    Ok(x.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pow_gives_a_finite_answer_or_says_why_there_is_none() {
        assert_eq!(float_pow(2.0, 0.5), Ok(2.0_f64.sqrt()));
        assert_eq!(float_pow(-2.0, 3.0), Ok(-8.0), "a negative base to a whole power has an answer");
        assert_eq!(float_pow(10.0, -400.0), Ok(0.0), "an answer that rounds to zero is rounding");
        assert_eq!(
            float_pow(-1.0, 0.5).unwrap_err(),
            "pow() of a negative number to a fractional power has no real answer: `(-1.0).pow(0.5)`"
        );
        assert_eq!(float_pow(0.0, -1.0).unwrap_err(), "pow() of zero to a negative power is division by zero: `0.0.pow(-1.0)`");
        assert_eq!(float_pow(10.0, 400.0).unwrap_err(), "pow() overflows: `10.0.pow(400.0)` does not fit in a Float");
        assert_eq!(float_pow(-10.0, 401.0).unwrap_err(), "pow() overflows: `(-10.0).pow(401.0)` does not fit in a Float");
    }

    #[test]
    fn a_built_programs_remainder_is_the_interpreters() {
        for (a, b) in [(1e17, 3.0), (-7.5, 2.0), (7.5, -2.0), (-0.0, 1.0), (1e308, 1e-10), (5.5, 2.5)] {
            let checked = corvid_ast::checked_float_arith(corvid_ast::BinaryOp::Mod, a, b).unwrap().unwrap();
            assert_eq!(float_rem(a, b).to_bits(), checked.to_bits(), "{a} % {b}");
        }
    }
}
