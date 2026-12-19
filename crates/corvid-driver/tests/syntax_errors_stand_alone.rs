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

/// What a tester wrote on 2026-12-18: a column and a parameter named
/// `tool`, a word the language keeps for itself.
const A_COLUMN_AND_A_PARAMETER_NAMED_TOOL: &str = r#"database shed:
    engine: sqlite
    location: "shed.sqlite"

table Loan:
    key id: Int numbered
    tool: String where not_blank
    borrower: String where not_blank

action lend(tool: String, borrower: String) -> Loan requires anyone:
    return Loan.add(tool, borrower)

calc label(loan: Loan, prefix: String) -> String:
    return prefix + loan.tool

agent first(loan: Loan) -> String:
    return label(loan, "On loan: ")
"#;

/// A reserved word used as a name is one error at each place it is
/// written, in words about that word, and nothing that follows from it:
/// the declaration is read with the word as its name, so its other
/// fields, its parameters and its uses are all still known.
#[test]
fn a_reserved_word_used_as_a_name_is_one_error_at_each_place() {
    let result = compile(A_COLUMN_AND_A_PARAMETER_NAMED_TOOL);
    let found = &result.diagnostics;
    // The column, the parameter, the parameter's use, and the column's.
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0056"; 4], "{found:#?}");
    for error in found {
        assert_eq!(error.message, "`tool` is a word the language keeps for itself, so it cannot be a name here", "{found:#?}");
        assert_eq!(
            error.hint.as_deref(),
            Some("use another name, such as `tool_name`: write `tool_name` here and wherever this name is used"),
            "{found:#?}"
        );
        assert_eq!(&A_COLUMN_AND_A_PARAMETER_NAMED_TOOL[error.span.start..error.span.end], "tool");
    }
    // `label` reads both of its parameters, on the line that names the column.
    assert!(result.warnings.is_empty(), "a parameter that is used is not called unused: {:#?}", result.warnings);
}

/// The same for another reserved word, as a field, a parameter and a
/// local name.
#[test]
fn the_same_holds_for_propose_as_a_field_a_parameter_and_a_local() {
    let source = "type Plan:\n    propose: String\n    owner: String\n\ncalc describe(propose: String, owner: String) -> String:\n    return owner\n\nagent shout(owner: String) -> String:\n    propose = describe(owner, \"!\")\n    return owner\n";
    let result = compile(source);
    let found = &result.diagnostics;
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0056"; 3], "{found:#?}");
    for error in found {
        assert_eq!(error.message, "`propose` is a word the language keeps for itself, so it cannot be a name here");
        assert!(error.hint.as_deref().is_some_and(|hint| hint.contains("`propose_name`")), "{found:#?}");
    }
    // `describe` never reads its parameter `propose`. That is not reported
    // while the declaration holds a syntax error: the name is about to change.
    assert!(result.warnings.is_empty(), "{:#?}", result.warnings);
}

/// A mistake of its own, in a declaration the reserved word is not in, is
/// still shown beside it, and so is an unused parameter there.
#[test]
fn a_reserved_name_hides_nothing_in_another_declaration() {
    let source = format!(
        "{A_COLUMN_AND_A_PARAMETER_NAMED_TOOL}\ncalc double(amount: Int, spare: Int) -> Int:\n    return amount + missing_total\n\nagent four() -> Int:\n    return double(2, 0)\n"
    );
    let result = compile(&source);
    let found = &result.diagnostics;
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0056", "E0056", "E0056", "E0056", "E0301"], "{found:#?}");
    assert!(found[4].message.contains("missing_total"), "{found:#?}");
    let warned: Vec<&str> = result.warnings.iter().map(|w| w.code).collect();
    assert_eq!(warned, ["W0214"], "{:#?}", result.warnings);
    assert!(result.warnings[0].message.contains("`spare`"), "{:#?}", result.warnings);
}

/// A line that does not parse is left out of its declaration, so a
/// parameter read only on that line looked unused. No warning comes from a
/// declaration that holds a syntax error; one in another declaration stays.
#[test]
fn no_unused_warning_comes_from_a_declaration_that_did_not_parse() {
    let source = "calc sum(first: Int, second: Int) -> Int:\n    total = first + second +\n    return 1\n\ncalc other(amount: Int, spare: Int) -> Int:\n    return amount\n\nagent main() -> Int:\n    return sum(1, 2) + other(3, 4)\n";
    let result = compile(source);
    assert_eq!(result.diagnostics.len(), 1, "{:#?}", result.diagnostics);
    let warned: Vec<&str> = result.warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(warned.len(), 1, "{warned:#?}");
    assert!(warned[0].contains("`spare`"), "{warned:#?}");
}
