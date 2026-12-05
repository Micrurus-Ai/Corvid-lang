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

/// How long `retries answered for: <duration>` keeps a call's answer
/// (retried action calls RA-1), from 1 minute to 720 hours, as a grant's
/// cap is: long enough for any retry, short enough that kept copies of
/// people's data do not pile up.
pub fn retries_answered_millis(kept: &RunRetention) -> Result<u64, String> {
    const SHORTEST: u64 = 60 * 1000;
    const LONGEST: u64 = 720 * 60 * 60 * 1000;
    let written = format!("{} {}", kept.count, kept.unit);
    let duration = crate::duration_literal_value(&kept.count, &kept.unit)?;
    let nanoseconds = duration.nanoseconds();
    let millis = if nanoseconds > 0 && nanoseconds % 1_000_000 == 0 { u64::try_from(nanoseconds / 1_000_000).ok() } else { None };
    match millis {
        Some(ms) if (SHORTEST..=LONGEST).contains(&ms) => Ok(ms),
        _ => Err(format!("`{written}` is not from 1 minute to 720 hours")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(count: &str, unit: &str) -> Result<u64, String> {
        kept_millis(&RunRetention { count: count.into(), unit: unit.into(), span: corvid_ast::Span::new(0, 0) })
    }

    #[test]
    fn retries_are_answered_for_one_minute_to_720_hours() {
        let answered = |count: &str, unit: &str| retries_answered_millis(&RunRetention { count: count.into(), unit: unit.into(), span: corvid_ast::Span::new(0, 0) });
        assert_eq!(answered("24", "hours").unwrap(), 24 * 60 * 60 * 1000);
        assert_eq!(answered("1", "minute").unwrap(), 60 * 1000);
        assert!(answered("30", "seconds").unwrap_err().contains("not from 1 minute to 720 hours"));
        assert!(answered("721", "hours").is_err());
        assert!(answered("2", "days").is_err(), "a day has no fixed length");
    }

    #[test]
    fn a_retention_is_a_duration_and_a_day_is_refused() {
        assert_eq!(kept("168", "hours").unwrap(), 168 * 60 * 60 * 1000);
        assert_eq!(kept("1", "hour").unwrap(), 60 * 60 * 1000);
        let day = kept("7", "days").unwrap_err();
        assert!(day.contains("no fixed length"), "{day}");
    }
}
