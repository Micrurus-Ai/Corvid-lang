//! Two mistakes of a first app with a table, each told what to write.

use corvid_driver::compile_to_ir_with_config_at_path;

fn errors(source: &str) -> Vec<(&'static str, String, Option<String>)> {
    let errors = compile_to_ir_with_config_at_path(source, std::path::Path::new("main.cor"), None).expect_err(source);
    errors.into_iter().map(|error| (error.code, error.message, error.hint)).collect()
}

const SHELF: &str = "database library:\n    engine: sqlite\n    location: \"books.sqlite\"\n\ntable Book:\n    key id: Int numbered\n    title: String\n\ntable Loan:\n    key book: Int\n    to: String\n\n";

/// `Book.find(7)` was told that `Book` is a type and not a value, and to
/// "call a tool or prompt that returns one".
#[test]
fn a_word_another_library_uses_for_a_table_is_told_corvids() {
    for (call, table, method, meant) in [
        ("Book.find(7)", "Book", "find", "get"),
        ("Book.create(\"Emma\")", "Book", "create", "add"),
        ("Loan.create(1, \"Ana\")", "Loan", "create", "insert"),
        ("Book.filter(b -> b.id == 1)", "Book", "filter", "where"),
        ("Book.remove(7)", "Book", "remove", "delete"),
        ("Book.update(7)", "Book", "update", "save"),
        ("Book.count()", "Book", "count", "all().count"),
        ("Book.gett(7)", "Book", "gett", "get"),
    ] {
        let found = errors(&format!("{SHELF}agent main() -> Int:\n    row = {call}\n    return 1\n"));
        assert_eq!(found, [("E0240", format!("`{table}` has no method `{method}`"), Some(format!("did you mean `{meant}`?")))], "{call}");
    }
}

/// `database: sqlite` was told that the name `database` was found where a
/// declaration was expected, "such as ... `database`".
#[test]
fn a_declarations_word_with_something_else_after_it_is_shown_its_first_line() {
    for (line, word, written) in [
        ("database: sqlite \"books.db\"\n", "database", "`database library:`"),
        ("table Book(id: Int)\n", "table", "`table Book:`"),
        ("action add_book -> Int:\n    return 1\n", "action", "`action add_book(title: String) -> Book requires anyone:`"),
        ("calc twice:\n    return 1\n", "calc", "`calc twice(n: Int) -> Int:`"),
    ] {
        let found = errors(&format!("{line}\nagent main() -> Int:\n    return 1\n"));
        let (_, message, _) = &found[0];
        assert!(message.contains(&format!("found the name `{word}`, expected its whole first line, such as {written}")), "{line}: {found:#?}");
    }
}
