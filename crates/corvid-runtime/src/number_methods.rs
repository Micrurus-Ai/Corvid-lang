//! The number methods whose answer is more than one machine instruction:
//! what `min`, `max`, `pow` and `%` give on two `Float`s, and the three methods
//! that can stop the program, with the sentence each stops with. The
//! interpreter and a built program both call these, so they agree on every
//! value, a NaN included (`min` and `max` answer the other number when one
//! is NaN), and say the same sentence.

pub fn float_min(left: f64, right: f64) -> f64 {
    left.min(right)
}

pub fn float_max(left: f64, right: f64) -> f64 {
    left.max(right)
}

pub fn float_pow(base: f64, exponent: f64) -> f64 {
    base.powf(exponent)
}

/// `a % b` on two `Float`s: the exact remainder, with the sign of `a`
/// (C's `fmod`). Cranelift has no remainder instruction, and computing it
/// as `a - trunc(a / b) * b` rounds the quotient first, so a built program
/// calls this, as the interpreter does.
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
