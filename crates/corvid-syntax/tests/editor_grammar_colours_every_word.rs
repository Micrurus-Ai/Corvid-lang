//! The VS Code extension colours every word of the language.
//!
//! The extension's grammar (`extensions/vscode-corvid/syntaxes/
//! corvid.tmLanguage.json`) is a list of patterns kept by hand. It fell
//! behind: `choice`, `table`, `database` and `action` were plain text in
//! an editor. This test reads the grammar and requires every word in
//! `corvid_syntax::coloured_words` to be named in one of its patterns, so
//! a word added to the language is coloured in the editor or the build
//! fails. The playground reads the same list through the browser checker.

use std::path::Path;

fn grammar() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions/vscode-corvid/syntaxes/corvid.tmLanguage.json");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// Whether a pattern of the grammar names `word`: as one of its
/// alternatives (`(word|`, `|word|`, `|word)` or `(word)`), or alone
/// between word boundaries, which the file writes as `\\bword\\b`.
fn names(grammar: &str, word: &str) -> bool {
    let alone = format!("{BOUNDARY}{word}{BOUNDARY}");
    [format!("({word}|"), format!("|{word}|"), format!("|{word})"), format!("({word})"), alone].iter().any(|form| grammar.contains(form.as_str()))
}

/// A word boundary as the grammar's JSON text holds it: two backslashes
/// and a `b`.
const BOUNDARY: &str = r"\\b";

#[test]
fn every_coloured_word_is_named_in_the_editor_grammar() {
    let grammar = grammar();
    let missing: Vec<&str> = corvid_syntax::coloured_words::coloured_words().into_iter().filter(|word| !names(&grammar, word)).collect();
    assert!(
        missing.is_empty(),
        "the editor grammar does not colour {} words of the language: {}\nAdd each to a pattern in extensions/vscode-corvid/syntaxes/corvid.tmLanguage.json.",
        missing.len(),
        missing.join(", ")
    );
}

#[test]
fn the_check_tells_a_named_word_from_a_missing_one() {
    let sample = r#"{"match": "\\b(agent|tool|prompt)\\b"}, {"match": "\\b(yield)\\b"}, {"match": "->|\\band\\b|\\bor\\b"}"#;
    for word in ["agent", "tool", "prompt", "yield", "and", "or"] {
        assert!(names(sample, word), "{word}");
    }
    for word in ["too", "prom", "table", "gent"] {
        assert!(!names(sample, word), "{word}");
    }
}
