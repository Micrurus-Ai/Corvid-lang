//! How many items a list can hold: the one rule both engines ask before
//! they build a list whose length a program worked out, such as
//! `range(start, end)`'s.
//!
//! A list is a 24-byte header and an 8-byte slot per item, and its size
//! must fit in an `i64`. That is the check the C runtime's
//! `corvid_list_new` makes, so a count this rule allows never fails it, and
//! the rule does not depend on the machine: both engines refuse the same
//! ranges with the same sentence.

/// The bytes of a list's header in the C runtime (`corvid_list`: its
/// length, its slots and its capacity).
const LIST_HEADER_BYTES: i64 = 24;

/// The most items a list can hold.
pub const MOST_ITEMS: i64 = (i64::MAX - LIST_HEADER_BYTES) / 8;

/// How many whole numbers `range(start, end)` holds: none when `end` is
/// not past `start`. More than a list can hold is refused with the
/// sentence both engines stop with.
pub fn range_length(start: i64, end: i64) -> Result<i64, String> {
    if end <= start {
        return Ok(0);
    }
    let count = i128::from(end) - i128::from(start);
    if count > i128::from(MOST_ITEMS) {
        return Err(format!("`range({start}, {end})` asks for {count} numbers, more than a list can hold (at most {MOST_ITEMS})"));
    }
    Ok(count as i64)
}

/// The sentence both engines stop with when `range(start, end)` is a count
/// a list can hold but the memory for it cannot be had. The size is chosen
/// before the list is built: a size past what the machine can address is
/// refused there on every system. A size the machine can address but not
/// back with memory may instead be given and then end the process when it
/// is filled, as the operating system decides.
pub fn range_out_of_memory(start: i64, end: i64) -> String {
    let count = range_length(start, end).unwrap_or(0);
    format!("there is not enough memory to build `range({start}, {end})`, a list of {count} numbers")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_memory_cannot_supply_names_the_range_and_its_count() {
        assert_eq!(
            range_out_of_memory(0, 1_000_000_000_000_000_000),
            "there is not enough memory to build `range(0, 1000000000000000000)`, a list of 1000000000000000000 numbers"
        );
    }

    #[test]
    fn a_range_holds_the_numbers_between_and_none_when_empty() {
        assert_eq!(range_length(0, 3), Ok(3));
        assert_eq!(range_length(-2, 2), Ok(4));
        assert_eq!(range_length(5, 5), Ok(0));
        assert_eq!(range_length(5, -5), Ok(0));
    }

    #[test]
    fn the_largest_range_a_list_holds_is_allowed_and_one_more_is_refused() {
        assert_eq!(range_length(0, MOST_ITEMS), Ok(MOST_ITEMS));
        assert_eq!(
            range_length(0, MOST_ITEMS + 1),
            Err(format!("`range(0, {})` asks for {} numbers, more than a list can hold (at most {MOST_ITEMS})", MOST_ITEMS + 1, MOST_ITEMS + 1))
        );
    }

    #[test]
    fn a_range_wider_than_an_int_is_counted_without_overflow() {
        let refused = range_length(i64::MIN, i64::MAX).unwrap_err();
        assert!(refused.contains("asks for 18446744073709551615 numbers"), "{refused}");
    }
}
