//! Names people bring from other languages where a value goes, and what
//! Corvid has for each. The one table, as `expected_types` is for types: an
//! undefined name is looked up here, so the error says what to write. Each
//! line it gives is compiled by
//! `crates/corvid-driver/tests/words_of_other_languages.rs`.

/// What to write for `name`, when it is a value or a function another
/// language has and Corvid writes differently.
pub fn what_corvid_writes(name: &str) -> Option<&'static str> {
    EXPECTED_WORDS.iter().find(|(names, _)| names.contains(&name)).map(|(_, say)| *say)
}

/// Each group of names with the sentence its error carries.
pub const EXPECTED_WORDS: &[(&[&str], &str)] = &[
    (&["print", "println", "printf", "puts", "echo", "console"], "a program shows what its `main` returns; there is no `print`. `corvid trace list` names the record of each run, with the steps it took"),
    (&["len"], "how many a list or a text holds is `xs.length()`"),
    (&["str", "String"], "a text of a number is `n.to_string()`"),
    (&["int", "parseInt", "Number"], "a whole number is read from a text with `text.parse_int()`, which gives a `Result`"),
    (&["float", "parseFloat"], "a number is read from a text with `text.parse_float()`, which gives a `Result`"),
    (&["null", "nil", "undefined", "NULL"], "a value that is absent is `None`, and one that is there is `Some(1)`"),
    (&["True", "TRUE"], "it is written `true`"),
    (&["False", "FALSE"], "it is written `false`"),
    (&["now", "datetime", "Date"], "the time now is `time_now()`, after `import \"std:time\" use time_now`"),
    (&["env", "getenv", "os", "process"], "a value from the environment is `secret(\"API_KEY\")`, after `import \"std:secrets\" use secret`"),
    (&["self", "this"], "a method names the value it is called on as its first parameter"),
    (&["enumerate"], "`for i in range(0, xs.length()):` counts, and `xs[i]` is the item"),
    (&["fetch", "requests", "axios", "http", "urllib"], "another service is called through a `connector`, which says what may be sent and read"),
];

#[cfg(test)]
mod tests {
    use super::EXPECTED_WORDS;

    #[test]
    fn a_name_is_in_one_group() {
        let mut seen = std::collections::BTreeSet::new();
        for name in EXPECTED_WORDS.iter().flat_map(|(names, _)| names.iter()) {
            assert!(seen.insert(*name), "`{name}` is in two groups");
        }
    }
}
