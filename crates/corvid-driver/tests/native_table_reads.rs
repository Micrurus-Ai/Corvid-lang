//! Native code reads a table's row with `get`, and refuses by name what it
//! does not read yet: a table with a column it cannot store, a `grounded`
//! table, a write or a query, and a `try` around a read. The driver and
//! the runtime ask one rule (`corvid_ir::table_not_native`).

use corvid_driver::{compile_to_ir, native_ability};

fn ability(src: &str) -> Result<(), String> {
    let ir = compile_to_ir(src).unwrap_or_else(|d| panic!("compile: {d:?}"));
    native_ability(&ir).map_err(|reason| reason.to_string())
}

/// A program over one table of `columns`, whose `main` reads row 1.
fn notes(database_extra: &str, columns: &str, main: &str) -> String {
    format!(
        "database notes:\n    engine: sqlite\n    location: \"notes.db\"\n{database_extra}\n\
         table Note in notes:\n    key id: Int numbered\n{columns}\n\
         {main}"
    )
}

const READ: &str = "agent main() -> Int:\n    found = Note.get(1)\n    return match found:\n        Some(n) -> n.id\n        None -> 0\n";

#[test]
fn a_read_of_a_plain_table_runs_natively() {
    let src = notes("", "    text: String\n    done: Bool\n    due: Option<Int>\n", READ);
    assert_eq!(ability(&src), Ok(()));
}

#[test]
fn a_secret_column_is_refused_by_name() {
    // A table with a sealed column cannot number its rows, so its key is
    // given.
    let src = notes(
        "    encryption: key(secret(\"NOTES_KEY\"))\n",
        "    text: String\n    token: Secret\n",
        READ,
    )
    .replace("key id: Int numbered", "key id: Int");
    let refused = ability(&src).unwrap_err();
    assert!(
        refused.contains("table `Note`'s column `token` holds a `Secret`, which native code does not seal and open yet"),
        "{refused}"
    );
    assert!(refused.contains("corvid run --target interp"), "{refused}");
}

#[test]
fn a_grounded_column_is_refused_by_name() {
    let src = notes("", "    text: Grounded<String>\n", READ);
    let refused = ability(&src).unwrap_err();
    assert!(refused.contains("column `text` holds a `Grounded` value"), "{refused}");
}

#[test]
fn a_write_is_refused_by_name() {
    let main = "agent main() -> Int:\n    added = Note.add(\"hello\")\n    return added.id\n";
    let refused = ability(&notes("", "    text: String\n", main)).unwrap_err();
    assert!(refused.contains("program writes or queries table `Note`"), "{refused}");
    assert!(refused.contains("native code reads a row with `get`"), "{refused}");
}

#[test]
fn a_try_around_a_read_is_refused_by_name() {
    let main = "agent first() -> Int:\n    found = Note.get(1)\n    return match found:\n        Some(n) -> n.id\n        None -> 0\n\n\
                agent main() -> Int:\n    return try first() else -1\n";
    let refused = ability(&notes("", "    text: String\n", main)).unwrap_err();
    assert!(refused.contains("it reads table `Note`, whose failure native code cannot catch yet"), "{refused}");
}
