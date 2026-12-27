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
        return Err(format!("sqrt() of a negative number ({}) — a silent NaN would poison downstream arithmetic", float_text(x)));
    }
    Ok(x.sqrt())
}

/// What a run stops with when a `Float` cannot become an `Int`:
/// `to_int_truncated()`, `floor()`, `ceil()` and `round()` on a value past
/// the `Int` range, or one that is not a finite number. The call itself is
/// named before it ([`float_to_int_failure`]).
pub const FLOAT_TO_INT_FAILURE: &str = "a Float outside the Int range, or not a finite number, cannot become an Int";

/// A method that makes a `Float` an `Int`. A built program passes its
/// [`FloatToInt::code`] to the failure it stops with
/// (`ffi_bridge::number_method_exports`), so both engines name it alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatToInt {
    Truncated,
    Floor,
    Ceil,
    Round,
}

impl FloatToInt {
    pub const ALL: [FloatToInt; 4] = [Self::Truncated, Self::Floor, Self::Ceil, Self::Round];

    /// The method's name as a program writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Truncated => "to_int_truncated",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Round => "round",
        }
    }

    /// The number a built program passes for it.
    pub fn code(self) -> i64 {
        match self {
            Self::Truncated => 1,
            Self::Floor => 2,
            Self::Ceil => 3,
            Self::Round => 4,
        }
    }

    pub fn of_code(code: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|method| method.code() == code)
    }
}

/// The sentence a run stops with when `method` on `value` gives no `Int`:
/// the call, as written, then [`FLOAT_TO_INT_FAILURE`].
pub fn float_to_int_failure(method: FloatToInt, value: f64) -> String {
    format!("`{}.{}()`: {FLOAT_TO_INT_FAILURE}", operand_text(value), method.name())
}

/// A whole `Float` (already truncated, floored, ceiled or rounded) as an
/// `Int`, or [`FLOAT_TO_INT_FAILURE`]. `2^63` is a `Float` while the
/// largest `Int` rounds up to it, so the upper end is excluded; ordered
/// comparisons refuse NaN and both infinities, as a built program's do.
pub fn float_to_int(whole: f64) -> Result<i64, &'static str> {
    if whole >= i64::MIN as f64 && whole < -(i64::MIN as f64) {
        Ok(whole as i64)
    } else {
        Err(FLOAT_TO_INT_FAILURE)
    }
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
    fn a_float_becomes_an_int_only_inside_the_int_range() {
        assert_eq!(float_to_int(-3.0), Ok(-3));
        assert_eq!(float_to_int(i64::MIN as f64), Ok(i64::MIN));
        for refused in [9223372036854775808.0, -9223372036854777856.0, 1e300, f64::NAN, f64::INFINITY] {
            assert_eq!(float_to_int(refused), Err(FLOAT_TO_INT_FAILURE), "{refused:?}");
        }
        assert_eq!(
            float_to_int_failure(FloatToInt::Round, 1e300),
            format!("`1.0e300.round()`: {FLOAT_TO_INT_FAILURE}")
        );
        assert_eq!(
            float_to_int_failure(FloatToInt::Truncated, -f64::INFINITY),
            format!("`{}.to_int_truncated()`: {FLOAT_TO_INT_FAILURE}", operand_text(-f64::INFINITY))
        );
        for method in FloatToInt::ALL {
            assert_eq!(FloatToInt::of_code(method.code()), Some(method));
        }
        assert_eq!(float_sqrt(-4.0).unwrap_err(), "sqrt() of a negative number (-4.0) — a silent NaN would poison downstream arithmetic");
    }

    #[test]
    fn a_built_programs_remainder_is_the_interpreters() {
        for (a, b) in [(1e17, 3.0), (-7.5, 2.0), (7.5, -2.0), (-0.0, 1.0), (1e308, 1e-10), (5.5, 2.5)] {
            let checked = corvid_ast::checked_float_arith(corvid_ast::BinaryOp::Mod, a, b).unwrap().unwrap();
            assert_eq!(float_rem(a, b).to_bits(), checked.to_bits(), "{a} % {b}");
        }
    }
}
