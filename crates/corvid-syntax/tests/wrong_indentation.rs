//! A line indented by the wrong amount is told so, once.
//!
//! An AI tester on 0.2.4 indented a line by two spaces more than its
//! block and read "unexpected end of input", then an error about a
//! top-level declaration on the next line. Neither mentioned
//! indentation. A line indented by too little was told "dedent does not
//! match any outer indent level", in the lexer's own words.

use corvid_syntax::{lex, parse_file, LexErrorKind, ParseErrorKind};

/// Indented further than the line above, where no block starts: one
/// error, at that line, and the lines after it are read as usual.
#[test]
fn a_line_indented_too_far_is_named_once_and_nothing_follows_from_it() {
    let source = "agent total(a: Int, b: Int) -> Int:\n    sum = a + b\n      doubled = sum * 2\n    return doubled\n";
    let tokens = lex(source).expect("the lines are indented by amounts that nest");
    let (_, errors) = parse_file(&tokens);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(matches!(errors[0].kind, ParseErrorKind::UnexpectedIndent), "{errors:#?}");
    assert_eq!(&source[errors[0].span.start..errors[0].span.end].trim(), &"", "the error is at the line's indentation");
    assert_eq!(source[..errors[0].span.start].matches('\n').count(), 2, "on the third line");
    assert_eq!(
        errors[0].kind.to_string(),
        "this line is indented further than the line above it, and no block starts there; a block starts only after a line that ends with `:`"
    );
    assert_eq!(errors[0].kind.code(), "E0061");
}

/// Indented by less than its block, by an amount no block around it
/// has: the message gives the line's indentation and the two it could
/// have meant.
#[test]
fn a_line_indented_too_little_is_told_the_two_blocks_it_falls_between() {
    let source = "agent total(a: Int, b: Int) -> Int:\n    sum = a + b\n  doubled = sum * 2\n    return doubled\n";
    let errors = lex(source).expect_err("two spaces match no block");
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].kind, LexErrorKind::InconsistentDedent { found: 2, inner: 4, outer: 0 });
    assert_eq!(
        errors[0].kind.to_string(),
        "this line is indented by 2 spaces, which matches no block around it; line it up with the block indented by 4 spaces, or with the one indented by 0 spaces"
    );
    assert_eq!(errors[0].kind.code(), "E0005", "the code keeps its meaning");
}

/// Inside a nested block the nearest two are named, not the outermost.
#[test]
fn inside_a_nested_block_the_nearest_blocks_are_named() {
    let source = "agent pick(a: Int) -> Int:\n    if a > 1:\n        x = 2\n      y = 3\n    return a\n";
    let errors = lex(source).expect_err("six spaces match no block");
    assert_eq!(errors[0].kind, LexErrorKind::InconsistentDedent { found: 6, inner: 8, outer: 4 });
}

/// A program indented as it should be is unaffected.
#[test]
fn a_well_indented_program_has_no_error() {
    let source = "agent pick(a: Int) -> Int:\n    if a > 1:\n        return 2\n    return a\n";
    let (_, errors) = parse_file(&lex(source).unwrap());
    assert!(errors.is_empty(), "{errors:#?}");
}
