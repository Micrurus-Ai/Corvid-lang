//! `mock ai.lookup(...)`, a mock of a tool reached through a module
//! imported whole, is not built yet. It failed with "found `.`, expected
//! `(`"; it now says that it is not built and what works today (market
//! readiness, item 10a). The proposal for building it is
//! `docs/proposals/mocking-a-whole-module-import.md`.

use corvid_syntax::{lex, parse_file, ParseErrorKind};

fn errors_of(source: &str) -> Vec<String> {
    let tokens = lex(source).expect("the source lexes");
    parse_file(&tokens).1.iter().map(|error| format!("{} {}", error.kind.code(), error.kind)).collect()
}

#[test]
fn a_mock_of_a_name_inside_a_whole_module_says_it_is_not_built_and_what_works() {
    let source = "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n";
    assert_eq!(
        errors_of(source),
        ["E0062 a mock cannot name `ai.lookup` yet: mocking a name inside a module imported whole is not built. Import the name with `use`, by adding `use lookup` to the line that imports `ai`, and write `mock lookup(...)`; a mock replaces a tool or a prompt, declared in this file or imported with `use`"]
    );
    let tokens = lex(source).unwrap();
    let (_, errors) = parse_file(&tokens);
    assert!(
        matches!(&errors[0].kind, ParseErrorKind::MockOfModuleMember { module, member } if module == "ai" && member == "lookup"),
        "{errors:#?}"
    );
}

/// What the message says to write parses.
#[test]
fn the_form_the_message_gives_parses() {
    let source = "import \"./ai\" as ai use lookup\n\nmock lookup(id: String) -> String:\n    return \"doc \" + id\n";
    assert!(errors_of(source).is_empty(), "{:#?}", errors_of(source));
}
