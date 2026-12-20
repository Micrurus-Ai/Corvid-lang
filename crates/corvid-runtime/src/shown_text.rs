//! How a program shows a `String` value: what `print` of a value inside a
//! structure, the REPL and every message that quotes a value write. The
//! interpreter and a built program's runtime both call this one function.

/// Text as a program shows a `String` value in a message: in double quotes,
/// with a quote, a backslash, a new line and a tab escaped.
pub fn shown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::shown_text;

    #[test]
    fn text_is_quoted_with_quotes_backslashes_new_lines_and_tabs_escaped() {
        assert_eq!(shown_text("a\"b\\c\nd\te"), "\"a\\\"b\\\\c\\nd\\te\"");
    }
}
