//! Type names people bring from other languages, and what Corvid has for
//! each. The one table: an undefined name written where a type goes is
//! looked up here, so the error says what to write.
//!
//! An entry is here only while it is true. Each names types Corvid has
//! today; `corvid-types` holds a test that every type an entry names in
//! backticks is one the checker knows, and that no name in the table has
//! become a type of Corvid's own.

/// What to write for `name`, when it is a type another language has and
/// Corvid spells differently or does not have yet.
pub fn what_corvid_has(name: &str) -> Option<&'static str> {
    EXPECTED_TYPES.iter().find(|(names, _)| names.contains(&name)).map(|(_, say)| *say)
}

/// Each group of names with the sentence its error carries.
pub const EXPECTED_TYPES: &[(&[&str], &str)] = &[
    (
        &["Date", "date", "LocalDate"],
        "a field cannot be a calendar date yet. `Instant` holds a moment in time, and `String` with a rule of your own holds a date as text: `String where a_date`, with `calc a_date(s: String) -> Bool` saying which text is one",
    ),
    (
        &["DateTime", "Datetime", "datetime", "Timestamp", "timestamp"],
        "a moment in time is an `Instant`",
    ),
    (&["Number", "number"], "a number is an `Int`, a `Float`, or a `Decimal` for money and other exact amounts"),
    (&["Boolean", "boolean", "bool"], "true or false is a `Bool`"),
    (&["string", "str", "Str", "Text", "text"], "text is a `String`"),
    (&["integer", "Integer", "int"], "a whole number is an `Int`"),
    (&["float", "double", "Double"], "a number with a fraction is a `Float`, or a `Decimal` where it must be exact"),
];

#[cfg(test)]
mod tests {
    use super::{what_corvid_has, EXPECTED_TYPES};

    #[test]
    fn a_name_is_in_one_group_and_other_names_get_no_guess() {
        assert!(what_corvid_has("Date").is_some_and(|say| say.contains("`Instant`")));
        assert_eq!(what_corvid_has("Wibble"), None);
        let mut seen = std::collections::BTreeSet::new();
        for name in EXPECTED_TYPES.iter().flat_map(|(names, _)| names.iter()) {
            assert!(seen.insert(*name), "`{name}` is in two groups");
        }
    }
}
