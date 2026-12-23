//! The one check every dollar amount the queue stores passes: a job's
//! budget, a schedule's budget, a loop's spend limit and a loop step's
//! spend. Each must be a finite number of dollars, zero or more. A
//! negative, NaN or infinite amount is refused by name where it is set,
//! never dropped or turned into a different amount: a spend limit that
//! vanished let a loop run with no limit at all.
//!
//! Zero is allowed everywhere, with the meaning it already had: a job or
//! schedule budget of zero carries no budget (what `corvid jobs enqueue`
//! and a server's durable run pass when none is given), a loop spend
//! limit of zero lets the loop spend nothing, and a step that spent
//! nothing records zero.

use crate::errors::RuntimeError;

/// Returns `value` when it is a finite number of dollars, zero or more,
/// and otherwise refuses it, naming `field` and the values allowed.
pub fn checked_dollar_amount(field: &str, value: f64) -> Result<f64, RuntimeError> {
    if value.is_finite() && value >= 0.0 {
        // `-0.0` passes `>= 0.0`; store it as plain zero.
        Ok(value + 0.0)
    } else {
        Err(RuntimeError::Other(format!(
            "std.queue {field} must be a number of dollars, zero or more, such as 0.25; {value} is not"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::checked_dollar_amount;

    #[test]
    fn zero_and_positive_amounts_are_kept() {
        assert_eq!(checked_dollar_amount("job budget_usd", 0.0).unwrap(), 0.0);
        assert_eq!(checked_dollar_amount("job budget_usd", 0.25).unwrap(), 0.25);
        let negative_zero = checked_dollar_amount("job budget_usd", -0.0).unwrap();
        assert!(negative_zero == 0.0 && negative_zero.is_sign_positive());
    }

    #[test]
    fn negative_nan_and_infinite_amounts_are_refused_by_name() {
        for (value, shown) in [
            (-1.0, "-1"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
        ] {
            let err = checked_dollar_amount("loop limit max_spend_usd", value)
                .unwrap_err()
                .to_string();
            assert!(err.contains("std.queue loop limit max_spend_usd must be a number of dollars, zero or more, such as 0.25"), "{err}");
            assert!(err.contains(&format!("{shown} is not")), "{err}");
        }
    }
}
