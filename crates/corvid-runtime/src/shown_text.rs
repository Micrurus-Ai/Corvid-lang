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

/// A control character, or one that draws nothing or changes the direction
/// text is read in. The joiners are left alone: words of several languages
/// and many emoji are written with them.
pub(crate) fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// Two texts that differ and look the same, such as `1 €` with a plain
/// space and with the no-break space a locale writes: each with the
/// characters the eye cannot tell written by their number, `1\u{a0}€`.
/// `None` when they are equal, or differ in what can be seen.
pub fn told_apart(left: &str, right: &str) -> Option<(String, String)> {
    let draws_nothing = |c: char| is_unseen(c) || matches!(c, '\u{200c}' | '\u{200d}');
    let odd_space = |c: char| c.is_whitespace() && c != ' ';
    let as_seen = |text: &str| text.chars().filter(|c| !draws_nothing(*c)).map(|c| if odd_space(c) { ' ' } else { c }).collect::<String>();
    let numbered = |text: &str| {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if draws_nothing(c) || odd_space(c) {
                out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            } else {
                out.push(c);
            }
        }
        out
    };
    (left != right && as_seen(left) == as_seen(right)).then(|| (numbered(left), numbered(right)))
}

#[cfg(test)]
mod tests {
    use super::{shown_text, told_apart};

    #[test]
    fn two_texts_that_look_the_same_are_told_apart() {
        let apart = |left: &str, right: &str| told_apart(left, right).map(|(l, r)| format!("{l} | {r}"));
        assert_eq!(apart("1,50\u{a0}€", "1,50 €").as_deref(), Some("1,50\\u{a0}€ | 1,50 €"));
        assert_eq!(apart("ab", "a\u{200b}b").as_deref(), Some("ab | a\\u{200b}b"));
        assert_eq!(apart("1 000", "1\u{202f}000").as_deref(), Some("1 000 | 1\\u{202f}000"));
        // What can be seen to differ, or does not differ, is left as it is.
        assert_eq!(apart("1,50\u{a0}€", "1,51 €"), None);
        assert_eq!(apart("1,50\u{a0}€", "1,50\u{a0}€"), None);
        assert_eq!(apart("ab", "a b"), None);
    }

    #[test]
    fn text_is_quoted_with_quotes_backslashes_new_lines_and_tabs_escaped() {
        assert_eq!(shown_text("a\"b\\c\nd\te"), "\"a\\\"b\\\\c\\nd\\te\"");
    }
}
