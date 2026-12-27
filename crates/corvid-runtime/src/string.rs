/// Parse a signed decimal Corvid Int after trimming Unicode whitespace.
pub fn parse_int(text: &str) -> Result<i64, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("not an integer: `{text}`"))
}

/// Parse a Corvid Float after trimming Unicode whitespace, as a query or a
/// form reads one (`corvid_public_json::number_text::float`): `2.5`,
/// `-1e3`, `+5`. Text never reads as NaN, an infinity, or zero from a
/// number that is not zero; each is an error naming the text, and a
/// number too large or too near zero is told what to write in the
/// sentence a server says for it
/// (docs/proposals/text-never-reads-as-nan-or-infinity.md). Both engines
/// call this, so a text one reads as a number the other does too.
pub fn parse_float(text: &str) -> Result<f64, String> {
    use corvid_public_json::number_text::{float, FloatText};
    use corvid_public_json::refusal_words::Why;
    let trimmed = text.trim();
    let what_to_write = || Why::not_a_float(trimmed).message();
    match float(trimmed) {
        FloatText::Holds(value) => Ok(value),
        FloatText::NotANumber => Err(format!("not a number: `{text}`")),
        FloatText::TooLarge => Err(format!("too large for a Float: `{text}`. {}", what_to_write())),
        FloatText::TooNearZero => Err(format!("too near zero for a Float: `{text}`. {}", what_to_write())),
    }
}

/// What a program stops with when it splits text on an empty separator.
/// The interpreter and a built program both say this sentence, so it is
/// written once, here.
pub const EMPTY_SEPARATOR: &str = "`split` needs a non-empty separator: to walk a string's characters, write `for c in s`";

/// Slice at Unicode scalar boundaries. Indices outside the string clamp to an end.
pub fn substring(text: &str, start: i64, end: i64) -> &str {
    let start = start.max(0);
    if end <= start {
        return "";
    }
    let mut boundaries = text.char_indices();
    let index = usize::try_from(start).unwrap_or(usize::MAX);
    let Some((first, _)) = boundaries.nth(index) else { return "" };
    let remaining = usize::try_from(end - start - 1).unwrap_or(usize::MAX);
    let last = boundaries.nth(remaining).map_or(text.len(), |(offset, _)| offset);
    &text[first..last]
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOO_LARGE: &str = "Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.";
    const NEAR_ZERO: &str = "Write 0, or a number no nearer to zero than 5e-324.";

    #[test]
    fn parse_float_reads_every_finite_number_as_before() {
        for (text, read) in [(" 2.5 ", 2.5), ("7", 7.0), (".5", 0.5), ("1.", 1.0), ("-1e3", -1000.0), ("1e-320", 1e-320), ("+5", 5.0), (" +2.5\n", 2.5)] {
            assert_eq!(parse_float(text), Ok(read), "`{text}`");
        }
        assert!(parse_float("-0.0").is_ok_and(|zero| zero == 0.0 && zero.is_sign_negative()));
    }

    #[test]
    fn parse_float_never_reads_nan_or_an_infinity() {
        for text in ["nan", "NaN", "-nan", "+nan", "inf", "-inf", "+INF", "infinity", "Infinity", " -Infinity "] {
            assert_eq!(parse_float(text), Err(format!("not a number: `{text}`")), "`{text}`");
        }
        for text in ["", "abc", "2,5", "++5", "+-5"] {
            assert_eq!(parse_float(text), Err(format!("not a number: `{text}`")), "`{text}`");
        }
    }

    #[test]
    fn parse_float_tells_a_number_it_cannot_hold_what_to_write() {
        for text in ["1e400", "-1e400", "+1e400"] {
            assert_eq!(parse_float(text), Err(format!("too large for a Float: `{text}`. {TOO_LARGE}")), "`{text}`");
        }
        for text in ["1e-500", "-2e-324"] {
            assert_eq!(parse_float(text), Err(format!("too near zero for a Float: `{text}`. {NEAR_ZERO}")), "`{text}`");
        }
    }
}
