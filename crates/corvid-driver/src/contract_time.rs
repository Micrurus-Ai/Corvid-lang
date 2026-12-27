//! When an Application Contract was made: the one rule every command that
//! publishes a contract follows for its `generated_at`
//! (docs/proposals/what-a-contracts-generated-at-means.md).
//!
//! The field is the time the contract was made from the program's source,
//! in RFC 3339 UTC to the second. When `SOURCE_DATE_EPOCH` is set it is
//! that time instead of the clock, so a reproducible build stays
//! byte-identical and a contract kept in a repository does not change on
//! every run.

use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// The environment variable the reproducible-builds convention names.
pub const SOURCE_DATE_EPOCH: &str = "SOURCE_DATE_EPOCH";

/// The `generated_at` of a contract made now: `SOURCE_DATE_EPOCH` when it
/// is set, the clock otherwise. A `SOURCE_DATE_EPOCH` that is not a whole
/// number of seconds is refused with a message that names it.
pub fn contract_generated_at() -> Result<String, String> {
    let pinned = std::env::var(SOURCE_DATE_EPOCH).ok();
    generated_at_from(pinned.as_deref(), OffsetDateTime::now_utc())
}

/// [`contract_generated_at`], given the variable's value and the clock.
pub fn generated_at_from(source_date_epoch: Option<&str>, now: OffsetDateTime) -> Result<String, String> {
    let when = match source_date_epoch.map(str::trim).filter(|value| !value.is_empty()) {
        None => now,
        Some(value) => value
            .parse::<i64>()
            .ok()
            .and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok())
            .ok_or_else(|| {
                format!(
                    "{SOURCE_DATE_EPOCH} is `{value}`, which is not a whole number of seconds since 1970-01-01. \
                     Set it to one, such as the commit's time from `git log -1 --format=%ct`, or unset it."
                )
            })?,
    };
    let when = when.replace_nanosecond(0).expect("zero nanoseconds is in range");
    when.format(&Rfc3339).map_err(|error| format!("the time {when} cannot be written as RFC 3339: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_766_740_443).unwrap().replace_nanosecond(123_456_789).unwrap()
    }

    #[test]
    fn without_source_date_epoch_it_is_the_clock_to_the_second() {
        assert_eq!(generated_at_from(None, clock()).unwrap(), "2025-12-26T09:14:03Z");
    }

    #[test]
    fn source_date_epoch_is_used_in_place_of_the_clock() {
        assert_eq!(generated_at_from(Some("1700000000"), clock()).unwrap(), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn an_empty_source_date_epoch_counts_as_unset() {
        assert_eq!(generated_at_from(Some(""), clock()).unwrap(), "2025-12-26T09:14:03Z");
    }

    #[test]
    fn a_source_date_epoch_that_is_not_seconds_is_refused_by_name() {
        let refused = generated_at_from(Some("yesterday"), clock()).unwrap_err();
        assert!(refused.starts_with("SOURCE_DATE_EPOCH is `yesterday`"), "{refused}");
        assert!(generated_at_from(Some("99999999999999999"), clock()).is_err(), "a time past year 9999 is refused");
    }
}
