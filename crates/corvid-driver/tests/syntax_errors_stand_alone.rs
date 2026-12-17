//! A file with a syntax error is told about its syntax errors and not
//! about what follows from them. Found by testers on 2026-12-16: a rule
//! that does not exist on a table's column also gave "wrong number of
//! arguments" at the line that adds a row, and an action with no
//! `requires` also gave "undefined name" where it is called.

use corvid_driver::{compile, compile_to_ir};

fn codes(source: &str) -> Vec<&'static str> {
    compile(source).diagnostics.iter().map(|d| d.code).collect()
}

const A_RULE_THAT_DOES_NOT_EXIST: &str = r#"database shelf:
    engine: sqlite
    location: "shelf.sqlite"

table Loan:
    key id: Int numbered
    item: String where len_between(1, 80)
    days: Int where range(1, 30)

agent lend(item: String, days: Int) -> Int:
    added = Loan.add(item, days)
    return 1
"#;

const AN_ACTION_WITH_NO_REQUIRES: &str = r#"traces: none

action rename(title: String) -> String:
    return title

agent main() -> String:
    return rename("a")
"#;

#[test]
fn a_syntax_error_is_shown_without_what_follows_from_it() {
    assert_eq!(codes(A_RULE_THAT_DOES_NOT_EXIST), ["E0056"], "the rule, and not the argument count at the row's add");
    assert_eq!(codes(AN_ACTION_WITH_NO_REQUIRES), ["E0056"], "the missing `requires`, and not an undefined name at the call");
}

#[test]
fn the_same_holds_where_a_program_is_compiled_to_run() {
    let errors = compile_to_ir(AN_ACTION_WITH_NO_REQUIRES).expect_err("the program has a syntax error");
    assert_eq!(errors.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0056"]);
}

#[test]
fn a_file_that_parses_keeps_every_error() {
    // Two unrelated mistakes, neither of them syntax: both are reported.
    let source = "agent main() -> Int:\n    first = missing_one\n    return missing_two\n";
    assert_eq!(codes(source), ["E0301", "E0301"]);
}

#[test]
fn every_syntax_error_of_a_file_is_still_shown() {
    let source = format!("{AN_ACTION_WITH_NO_REQUIRES}\naction again(title: String) -> String:\n    return title\n");
    assert_eq!(codes(&source), ["E0056", "E0056"]);
}

/// A mistake of its own, in a declaration the syntax error does not touch,
/// is shown beside it (readiness 193): the file is not fixed one round at
/// a time. The undefined name at the call to the broken action still
/// follows from it and stays out.
#[test]
fn an_unrelated_mistake_is_shown_beside_a_syntax_error() {
    let source = format!("{AN_ACTION_WITH_NO_REQUIRES}\nagent count() -> Int:\n    return missing_total\n");
    let found = compile(&source).diagnostics;
    let codes: Vec<&str> = found.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E0056", "E0301"], "{found:#?}");
    assert!(found[1].message.contains("missing_total"), "{found:#?}");
}
