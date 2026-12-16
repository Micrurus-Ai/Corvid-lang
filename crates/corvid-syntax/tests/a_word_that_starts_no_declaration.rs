//! A word that starts no declaration is told the ones a program is made of.
//!
//! The message listed "agent, tool, prompt, server, eval, test, fixture,
//! mock, type, session, memory, import, extend, effect, @annotation": the
//! list of an earlier Corvid, without `calc`, `action`, `table`,
//! `database`, `choice` or `identity`, which a first application uses. An
//! AI tester building its own application wrote `def` and was shown it
//! (market readiness, 2026-12-16).

use corvid_syntax::{lex, parse_file};

fn refused(src: &str) -> String {
    let tokens = lex(src).expect("lex");
    let (_, errors) = parse_file(&tokens);
    errors.first().map(|error| error.kind.to_string()).unwrap_or_else(|| panic!("`{src}` was accepted"))
}

#[test]
fn it_is_told_the_declarations_a_first_application_uses() {
    let said = refused("widget Thing:\n    name: String\n");
    for word in ["agent", "calc", "action", "prompt", "tool", "type", "choice", "table", "database", "identity", "server", "test", "import"] {
        assert!(said.contains(&format!("`{word}`")), "`{word}` is missing from: {said}");
    }
}

/// Every word the message offers does start a declaration: none of them is
/// refused with this same message.
#[test]
fn every_word_it_offers_starts_a_declaration() {
    let offered = refused("widget Thing:\n    name: String\n");
    let list = offered.split("such as").nth(1).unwrap_or_else(|| panic!("no list in: {offered}"));
    let words: Vec<&str> = list.split('`').skip(1).step_by(2).collect();
    assert!(words.len() >= 10, "{offered}");
    for word in words {
        // Some of them are words only before a name: `calc total(`,
        // `table Loan:`. Whatever follows is wrong here on purpose; the
        // word is taken as a declaration when the complaint is about
        // something else.
        let taken = [format!("{word} probe(\n"), format!("{word} Probe:\n"), format!("{word} @\n")]
            .iter()
            .any(|src| !refused(src).contains("expected a declaration, such as"));
        assert!(taken, "`{word}` is offered and starts nothing");
    }
}

#[test]
fn another_languages_word_for_a_function_is_told_corvids_two() {
    for word in ["def", "function", "func"] {
        let said = refused(&format!("{word} total(a: Int) -> Int:\n    return a\n"));
        assert!(said.contains("`calc`") && said.contains("`agent`"), "{word}: {said}");
    }
}
