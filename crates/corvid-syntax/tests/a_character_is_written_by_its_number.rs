//! `"\u{a0}"` is the character with that Unicode number. A failed test shows
//! a no-break space so, and what it showed could not be written.

use corvid_syntax::{lex, LexErrorKind, TokKind};

fn text(source: &str) -> String {
    match &lex(source).unwrap_or_else(|errors| panic!("{source}: {errors:?}"))[0].kind {
        TokKind::StringLit(text) => text.clone(),
        other => panic!("{source}: {other:?}"),
    }
}

#[test]
fn a_character_is_read_by_its_number_in_both_kinds_of_text() {
    assert_eq!(text(r#""12\u{a0}345,60\u{a0}zł""#), "12\u{a0}345,60\u{a0}zł");
    assert_eq!(text(r#""""a\u{1F35E}b""""#), "a\u{1F35E}b");
    assert_eq!(text(r#""\u{0}\u{41}\u{10ffff}""#), "\0A\u{10ffff}");
    // Two backslashes are one, and what follows is text.
    assert_eq!(text(r#""\\u{a0}""#), r"\u{a0}");
}

/// What a failed test prints of a text reads back as that text.
#[test]
fn what_a_message_shows_reads_back() {
    for written in ["R$\u{a0}1.234,50", "a\u{200b}b", "line\nnext\t\"quoted\" \\ end"] {
        assert_eq!(text(&format!("{written:?}")), written, "{written:?}");
    }
}

#[test]
fn a_number_that_is_no_character_is_told_once_and_the_line_is_read_on() {
    for (source, shown) in [
        (r#""a\u{}b" + 1"#, r"\u{}"),
        (r#""a\u{d800}b" + 1"#, r"\u{d800}"),
        (r#""a\u{110000}b" + 1"#, r"\u{110000}"),
        (r#""a\u{1234567}b" + 1"#, r"\u{1234567}"),
        (r#""a\u{zz}b" + 1"#, r"\u{"),
        (r#""a\u00a0b" + 1"#, r"\u"),
        (r#""a\u" + 1"#, r"\u"),
    ] {
        let errors = lex(source).unwrap_err();
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        assert_eq!(errors[0].kind, LexErrorKind::InvalidCharacterNumber(shown.to_string()), "{source}");
        assert_eq!((errors[0].kind.code(), &source[errors[0].span.start..errors[0].span.end]), ("E0004", shown), "{source}");
        assert!(errors[0].kind.hint().unwrap().contains(r"`\u{a0}` is a no-break space"));
    }
}

#[test]
fn an_escape_there_is_none_of_is_told_the_ones_there_are() {
    let errors = lex(r#""a\qb""#).unwrap_err();
    let hint = errors[0].kind.hint().unwrap();
    for escape in [r"`\n`", r"`\t`", r"`\r`", r#"`\"`"#, r"`\\`", r"`\0`", r"`\u{a0}`"] {
        assert!(hint.contains(escape), "{escape}: {hint}");
        // Each is one a text can hold.
        assert_eq!(text(&format!("\"{}\"", escape.trim_matches('`'))).chars().count(), 1, "{escape}");
    }
}
