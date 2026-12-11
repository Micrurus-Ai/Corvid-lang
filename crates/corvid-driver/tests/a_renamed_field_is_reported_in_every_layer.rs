//! Rename a field and the compiler shows every place it touches, in
//! every layer.
//!
//! One table column is read by a model call, a browser view, a database
//! query and a served route, all in one program. Renaming the column in
//! its declaration and nowhere else must be refused at each of those four
//! uses, by line. This is the front page's "one source of truth" claim:
//! the four layers read the one declaration, so none can go stale
//! unnoticed.

const PROGRAM: &str = r#"import "std:ui" as ui

database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket in desk:
    key id: Int
    customer: String
    message: String

prompt triage(message: String) -> String:
    "Label this support message Low, Normal or Urgent: {message}"

agent label(ticket: Ticket) -> String:
    return triage(ticket.message)          # the AI

agent card(ticket: Ticket) -> ui.View:
    return ui.text(ticket.message)         # the interface

agent matching(wanted: String) -> Int:
    return Ticket.where(t -> t.message == wanted).count()   # the database

traces: none

server helpdesk:
    route POST "/echo" body Ticket -> json String:
        return body.message                # the API
"#;

/// The lines of `source` the compiler reports an unknown field on.
fn lines_with_an_unknown_field(source: &str) -> Vec<String> {
    let saved = tempfile::tempdir().expect("a directory for the program");
    let path = saved.path().join("main.cor");
    std::fs::write(&path, source).expect("write the program");
    match corvid_driver::compile_to_ir_with_config_at_path(source, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "E0202" && diagnostic.origin.is_none())
            .map(|diagnostic| {
                let line = source[..diagnostic.span.start].matches('\n').count();
                source.lines().nth(line).unwrap_or("").to_string()
            })
            .collect(),
    }
}

#[test]
fn the_program_compiles_before_the_rename() {
    assert_eq!(lines_with_an_unknown_field(PROGRAM), Vec::<String>::new());
}

#[test]
fn renaming_a_column_is_refused_at_its_use_in_the_ai_the_interface_the_database_and_the_api() {
    let renamed = PROGRAM.replace("    message: String\n", "    text: String\n");
    assert_ne!(renamed, PROGRAM, "the declaration was renamed");
    let reported = lines_with_an_unknown_field(&renamed);
    for layer in ["# the AI", "# the interface", "# the database", "# the API"] {
        assert!(
            reported.iter().any(|line| line.ends_with(layer)),
            "the use in {} is not reported; reported lines: {reported:#?}",
            &layer[2..]
        );
    }
}
