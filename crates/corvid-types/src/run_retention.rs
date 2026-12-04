//! `runs kept: <duration>` (durable action runs DR-1): how long a finished
//! durable run's result stays readable, in milliseconds. One rule, read by
//! the checker, the lowering and so `corvid serve`. The duration is the
//! language's duration literal, so a day, which has no fixed length, is
//! refused with the language's own hint.

use corvid_ast::RunRetention;

/// The retention in milliseconds, or why it is not one.
pub fn kept_millis(retention: &RunRetention) -> Result<u64, String> {
    let written = format!("{} {}", retention.count, retention.unit);
    let duration = crate::duration_literal_value(&retention.count, &retention.unit)?;
    let nanoseconds = duration.nanoseconds();
    if nanoseconds <= 0 || nanoseconds % 1_000_000 != 0 {
        return Err(format!("`runs kept: {written}` must be a positive whole number of milliseconds"));
    }
    Ok(u64::try_from(nanoseconds / 1_000_000).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(count: &str, unit: &str) -> Result<u64, String> {
        kept_millis(&RunRetention { count: count.into(), unit: unit.into(), span: corvid_ast::Span::new(0, 0) })
    }

    #[test]
    fn a_retention_is_a_duration_and_a_day_is_refused() {
        assert_eq!(kept("168", "hours").unwrap(), 168 * 60 * 60 * 1000);
        assert_eq!(kept("1", "hour").unwrap(), 60 * 60 * 1000);
        let day = kept("7", "days").unwrap_err();
        assert!(day.contains("no fixed length"), "{day}");
    }
}
