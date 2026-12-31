//! An error's place in the source, as the interpreter once wrote it at the
//! start of a message: `[12..15] `, two byte offsets. A person reading an
//! answer is not shown it, and a run's record no longer carries it, so a
//! record written before that is read without it.

/// `text` without a leading `[12..15] `. Only two numbers joined by `..`
/// are a position: text that starts with other words in brackets is kept
/// as it is.
pub fn without_position(text: &str) -> &str {
    let Some(rest) = text.strip_prefix('[') else { return text };
    let Some((span, after)) = rest.split_once("] ") else { return text };
    let is_span = span.split_once("..").is_some_and(|(from, to)| {
        !from.is_empty() && !to.is_empty() && from.bytes().chain(to.bytes()).all(|b| b.is_ascii_digit())
    });
    if is_span { after } else { text }
}

#[cfg(test)]
mod tests {
    use super::without_position;

    #[test]
    fn only_two_numbers_joined_by_two_dots_are_a_position() {
        assert_eq!(without_position("[0..0] `x`: no"), "`x`: no");
        assert_eq!(without_position("[141..149] unusable reply"), "unusable reply");
        for kept in ["[draft] not a position", "[1..x] no", "[..4] no", "[1..] no", "[1.2] no", "[1..2]no", "no position", "[1..2"] {
            assert_eq!(without_position(kept), kept);
        }
    }
}
