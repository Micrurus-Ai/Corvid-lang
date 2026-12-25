//! `choice` declares a type with several options. `type` with a `|`
//! before each option, the spelling before it, compiles for the period
//! `docs/stability.md` gives with the warning `W0216`.

use corvid_driver::analyze_with_config_at_path;
use std::path::Path;

/// Each warning of `source` as its code and the text it points at.
fn warnings(source: &str) -> Vec<(&'static str, &str, String)> {
    let result = analyze_with_config_at_path(source, Path::new("main.cor"), None);
    assert!(result.ok(), "{:#?}", result.diagnostics);
    result.warnings.into_iter().map(|w| (w.code, &source[w.span.start..w.span.end], format!("{} {}", w.message, w.hint.unwrap_or_default()))).collect()
}

const MAIN: &str = "\nagent main() -> Status:\n    return Open\n";

#[test]
fn a_type_with_options_is_accepted_with_a_warning_that_says_what_to_write() {
    let source = format!("public type Status:\n    @status(404)\n    | Open\n    | Closed(reason: String)\n{MAIN}");
    let found = warnings(&source);
    assert_eq!(found.len(), 1, "{found:?}");
    let (code, at, said) = &found[0];
    assert_eq!((*code, *at), ("W0216", "type"));
    assert!(said.contains("write `choice Status:`"), "{said}");
    assert!(said.contains("`Open` on a line of its own"), "{said}");
    assert!(said.contains("corvid upgrade apply"), "{said}");
}

#[test]
fn a_choice_a_record_and_an_alias_give_no_warning() {
    let source = format!("choice Status:\n    Open\n    Closed(reason: String)\n\ntype CustomerId = String\n\ntype Order:\n    id: CustomerId\n    status: Status\n{MAIN}");
    assert_eq!(warnings(&source), []);
}
