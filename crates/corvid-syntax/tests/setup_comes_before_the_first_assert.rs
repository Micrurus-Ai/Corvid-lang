//! A test's setup comes before its first `assert`.
//!
//! After the first assertion of a `test` or an `eval`, every line must be
//! an assertion. Two AI testers on 0.2.4 wrote a line of setup between two
//! assertions and learned the rule from the compiler, because the testing
//! chapter did not say it. The chapter says it now, in the compiler's own
//! words; this holds those words, so the two cannot drift apart.

use corvid_syntax::{lex, parse_file, ParseErrorKind};

fn errors_of(source: &str) -> Vec<String> {
    let tokens = lex(source).expect("the source lexes");
    parse_file(&tokens).1.iter().map(|error| format!("{} {}", error.kind.code(), error.kind)).collect()
}

const AGENT: &str = "agent double(n: Int) -> Int:\n    return n * 2\n\n";

#[test]
fn a_line_of_setup_after_an_assertion_is_refused_with_what_to_do() {
    let source = format!("{AGENT}test doubles:\n    first = double(2)\n    assert first == 4\n    second = double(3)\n    assert second == 6\n");
    assert_eq!(
        errors_of(&source),
        ["E0060 every line after the first `assert` of this test must be an assertion, and setup between assertions is not supported yet; move this line above the first `assert`, or start another test"]
    );
}

#[test]
fn the_same_holds_for_an_eval() {
    let source = format!("{AGENT}eval doubles:\n    first = double(2)\n    assert first == 4\n    second = double(3)\n    assert second == 6\n");
    let errors = errors_of(&source);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("E0060 every line after the first `assert` of this eval must be an assertion"), "{errors:#?}");
}

/// The two ways the message gives, both of which compile: the setup
/// moved above the first assertion, and a second test.
#[test]
fn both_ways_the_message_gives_compile() {
    let moved = format!("{AGENT}test doubles:\n    first = double(2)\n    second = double(3)\n    assert first == 4\n    assert second == 6\n");
    assert!(errors_of(&moved).is_empty(), "{:#?}", errors_of(&moved));
    let two = format!("{AGENT}test doubles_two:\n    first = double(2)\n    assert first == 4\n\ntest doubles_three:\n    second = double(3)\n    assert second == 6\n");
    assert!(errors_of(&two).is_empty(), "{:#?}", errors_of(&two));
}

#[test]
fn a_reader_of_the_parse_error_can_tell_which_declaration_it_is() {
    let source = format!("{AGENT}test doubles:\n    assert double(2) == 4\n    extra = double(3)\n");
    let tokens = lex(&source).unwrap();
    let (_, errors) = parse_file(&tokens);
    assert!(matches!(&errors[0].kind, ParseErrorKind::SetupAfterAssertion { declaration } if declaration == "test"), "{errors:#?}");
}
