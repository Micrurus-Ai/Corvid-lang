//! The arithmetic of worst-case amounts (exact money EM-3).
//!
//! The cost analysis adds and multiplies each dimension (`cost`, `tokens`,
//! `latency_ms`) exactly, as `Decimal`, so `@budget($0.30)` admits three
//! $0.10 calls and refuses a fourth with no float error either way. A
//! worst case past what `Decimal` holds is held at the largest amount it
//! holds: an over-estimate, which every budget refuses, never a wrap and
//! never an under-estimate. A budget bound must never under-estimate.

pub use corvid_decimal::Decimal;

/// The largest amount `Decimal` holds, where a worst case past it is held.
pub fn largest() -> Decimal {
    Decimal::from_parts(10_i128.pow(corvid_decimal::MAX_DIGITS) - 1, 0).expect("38 digits at scale 0")
}

/// `a + b`, held at [`largest`] past it.
pub fn add(a: Decimal, b: Decimal) -> Decimal {
    a.checked_add(&b).unwrap_or_else(|_| if a.is_negative() && b.is_negative() { largest().negate() } else { largest() })
}

/// `amount × times`, held at [`largest`] past it.
pub fn times(amount: Decimal, times: u64) -> Decimal {
    let count = i64::try_from(times).map(Decimal::from_int).unwrap_or_else(|_| largest());
    amount
        .checked_mul(&count)
        .unwrap_or_else(|_| if amount.is_negative() { largest().negate() } else { largest() })
}

/// A number the AST still holds as `f64` (a token count, a latency), read
/// exactly: the shortest decimal that reads back as it. One that is not a
/// finite number is held at [`largest`], so it never lowers a worst case.
pub fn from_number(number: f64) -> Decimal {
    Decimal::from_float(number).unwrap_or_else(|_| if number < 0.0 { largest().negate() } else { largest() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

    #[test]
    fn worst_cases_add_and_scale_exactly() {
        assert_eq!(add(add(d("0.1"), d("0.1")), d("0.1")), d("0.3"));
        assert_eq!(times(d("0.1"), 3), d("0.3"));
        assert_eq!(from_number(0.15), d("0.15"));
    }

    #[test]
    fn a_worst_case_past_what_decimal_holds_is_held_at_the_largest() {
        assert_eq!(add(largest(), d("1")), largest());
        assert_eq!(times(largest(), 2), largest());
        assert_eq!(from_number(f64::INFINITY), largest());
    }
}
