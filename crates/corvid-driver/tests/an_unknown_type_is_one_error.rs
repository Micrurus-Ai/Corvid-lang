//! A type name Corvid does not have is one error, at the name, saying
//! what to write. Found by testers on 2026-12-18: a column `due: Date`
//! gave "undefined name `Date`" with no word on what holds a date, and
//! three more errors that only followed from it: "`<unknown>` has no
//! method `to_string`", "column `due` is stored as JSON, so the database
//! cannot order it" and "field `due` cannot be a form field".

use corvid_driver::{compile, render_all_pretty, Diagnostic};
use std::path::Path;

const A_COLUMN_THAT_IS_A_DATE: &str = r#"database garden:
    engine: sqlite
    location: "garden.sqlite"

table Task:
    key id: Int numbered
    title: String
    due: Date

type NewTask:
    title: String
    due: Date

calc due_text(task: Task) -> String:
    return task.due.to_string()

agent upcoming() -> List<Task>:
    return Task.all().order_by(fn (t) -> t.due)

action add_task(task: NewTask) -> String requires anyone:
    return task.title

agent page() -> String:
    return form_for(add_task, "Add")
"#;

fn found(source: &str) -> Vec<Diagnostic> {
    let diagnostics = compile(source).diagnostics;
    println!("{}", render_all_pretty(&diagnostics, Path::new("garden.cor"), source));
    diagnostics
}

fn shown(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics.iter().map(|d| format!("[{}] {}", d.code, d.message)).collect()
}

#[test]
fn an_unknown_type_is_reported_once_at_each_place_it_is_written() {
    let diagnostics = found(A_COLUMN_THAT_IS_A_DATE);
    let shown = shown(&diagnostics);
    // Written twice, in the table and in the record: one error at each,
    // and nothing at the method call, the ordering or the form.
    assert_eq!(diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0301", "E0301"], "{shown:#?}");
    for diagnostic in &diagnostics {
        assert_eq!(&A_COLUMN_THAT_IS_A_DATE[diagnostic.span.start..diagnostic.span.end], "Date", "{shown:#?}");
    }
    assert!(!shown.iter().any(|m| m.contains("<unknown>")), "{shown:#?}");
}

#[test]
fn a_filter_on_the_column_and_a_type_holding_the_unknown_one_add_no_error() {
    // Compared in a query, the column is not "stored as JSON" either, and
    // `Option<Date>` is no more a known type than `Date`.
    let source = r#"database garden:
    engine: sqlite
    location: "garden.sqlite"

table Task:
    key id: Int numbered
    title: String
    day: Date
    due: Option<Date>

type NewTask:
    title: String
    due: Option<Date>

agent upcoming(day: String) -> List<Task>:
    return Task.where(fn (t) -> t.day == day).order_by(fn (t) -> t.due)

action add_task(task: NewTask) -> String requires anyone:
    return task.title

agent page() -> String:
    return form_for(add_task, "Add")
"#;
    let diagnostics = found(source);
    assert_eq!(diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0301", "E0301", "E0301"], "{:#?}", shown(&diagnostics));
}

#[test]
fn a_type_expected_from_another_language_names_what_corvid_has() {
    let hint_for = |written: &str| {
        let source = format!("type Entry:\n    value: {written}\n");
        let diagnostics = found(&source);
        assert_eq!(diagnostics.len(), 1, "{:#?}", shown(&diagnostics));
        assert_eq!(diagnostics[0].message, format!("undefined name `{written}`"));
        diagnostics[0].hint.clone().unwrap_or_default()
    };
    let date = hint_for("Date");
    assert!(date.contains("cannot be a calendar date yet"), "{date}");
    assert!(date.contains("`Instant`") && date.contains("`String`"), "{date}");
    for written in ["DateTime", "Timestamp"] {
        assert!(hint_for(written).contains("`Instant`"), "{written}");
    }
    let number = hint_for("Number");
    assert!(number.contains("`Int`") && number.contains("`Float`") && number.contains("`Decimal`"), "{number}");
    assert!(hint_for("Boolean").contains("`Bool`"));
    for written in ["string", "str"] {
        assert!(hint_for(written).contains("`String`"), "{written}");
    }
    for written in ["integer", "int"] {
        assert!(hint_for(written).contains("`Int`"), "{written}");
    }
    // A name that is nobody's habit gets no guess.
    assert_eq!(hint_for("Wibble"), "");
}

#[test]
fn a_misspelt_type_of_the_program_is_offered() {
    let source = "type Invoice:\n    total: Int\n\ntype Batch:\n    first: Invoise\n";
    let diagnostics = found(source);
    assert_eq!(diagnostics.len(), 1, "{:#?}", shown(&diagnostics));
    assert_eq!(diagnostics[0].hint.as_deref(), Some("did you mean `Invoice`?"));
}

#[test]
fn a_mistake_that_does_not_follow_from_the_unknown_type_is_still_reported() {
    // `missing` is undefined whatever `Date` is, and `title` has no
    // method `shout` whatever `due` is.
    let source = format!(
        "{A_COLUMN_THAT_IS_A_DATE}\nagent other(task: Task) -> String:\n    first = missing\n    return task.title.shout()\n"
    );
    let diagnostics = found(&source);
    let shown = shown(&diagnostics);
    assert_eq!(diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0301", "E0301", "E0301", "E0240"], "{shown:#?}");
    assert!(shown.iter().any(|m| m.contains("undefined name `missing`")), "{shown:#?}");
    assert!(shown.iter().any(|m| m.contains("`String` has no method `shout`")), "{shown:#?}");
}
