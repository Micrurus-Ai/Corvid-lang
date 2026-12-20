//! What a program says when it changes a map's value in place
//! (`counts[k] += 1`) under a key the map does not hold.
//!
//! The interpreter and a built program both stop with this sentence, so it
//! is written once, here: the interpreter's error calls [`sentence`], and
//! native code's stop calls it through the runtime.

/// The sentence, with `key` already shown as the program shows a value:
/// text in double quotes (see [`crate::shown_text`]), an `Int` or a `Bool` bare.
pub fn sentence(key: &str) -> String {
    format!("the map has no key {key} to change: set it first, with `map[key] = value`")
}

#[cfg(test)]
mod tests {
    use super::sentence;
    use crate::shown_text::shown_text;

    #[test]
    fn a_text_key_is_quoted_and_escaped_and_an_int_key_is_bare() {
        assert_eq!(sentence(&shown_text("cy")), "the map has no key \"cy\" to change: set it first, with `map[key] = value`");
        assert_eq!(shown_text("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(sentence("7"), "the map has no key 7 to change: set it first, with `map[key] = value`");
    }
}
