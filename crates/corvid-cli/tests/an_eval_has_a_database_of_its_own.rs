//! `corvid eval` never opens the application's database: each eval finds
//! the declared tables with no rows, and what it adds is gone when it ends.
//! It ran on the application's own database, so each run of an eval that
//! adds a row left one among a person's data, and the same eval passed under
//! `corvid test`, which gives it a database, and failed here.

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = r#"database desk:
    engine: sqlite
    location: "desk.db"

table Note in desk:
    key id: Int numbered
    text: String

agent keep(text: String) -> Int:
    return Note.add(text).id

agent main() -> Int:
    return keep("the application's own")

eval the_first_note_is_number_one:
    first = keep("an eval's")
    assert first == 1

eval each_eval_starts_with_no_rows:
    first = keep("another eval's")
    assert first == 1
"#;

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir).args(args).output().unwrap()
}

#[track_caller]
fn succeeds(ran: Output) {
    let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    assert!(ran.status.success(), "{said}");
}

fn notes(dir: &Path) -> Vec<String> {
    let connection = rusqlite::Connection::open(dir.join("desk.db")).unwrap();
    let mut rows = connection.prepare("SELECT text FROM \"Note\" ORDER BY id").unwrap();
    let texts = rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
    texts
}

#[test]
fn an_eval_leaves_the_applications_rows_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    succeeds(corvid(dir.path(), &["migrate", "plan", "main.cor"]));
    succeeds(corvid(dir.path(), &["migrate", "up", "--database", "desk.db"]));
    succeeds(corvid(dir.path(), &["run", "--target", "interp", "main.cor"]));
    assert_eq!(notes(dir.path()), ["the application's own"]);

    for command in ["eval", "test", "eval"] {
        succeeds(corvid(dir.path(), &[command, "main.cor"]));
        assert_eq!(notes(dir.path()), ["the application's own"], "after `corvid {command}`");
    }
}

/// No migration is needed: the tables are made from the declarations.
#[test]
fn an_eval_needs_no_migrated_database() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    succeeds(corvid(dir.path(), &["eval", "main.cor"]));
    assert!(!dir.path().join("desk.db").exists(), "the application's database is not even made");
}
