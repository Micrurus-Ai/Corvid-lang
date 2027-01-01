//! A program built with `corvid build` starts only when each table it
//! declares is in its database as declared: the check `corvid run` makes
//! before it runs the program, with the same questions and the same words,
//! under the built program's own name.
//!
//! A built program used to start on whatever the database held. After a
//! column's type changed in the source with no migration, `corvid run`
//! refused and the built program ran and counted the old table's rows.
//!
//! Each test runs the same program under `corvid run` and as the program
//! `corvid build` makes, and compares what each said.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The program as its migration was planned and applied: `kind` may be
/// empty.
const MIGRATED: &str = r#"database library:
    engine: sqlite
    location: "books.sqlite"

choice Genre:
    Fiction
    History

table Book:
    key id: Int
    title: String
    kind: Option<Genre>

agent main() -> Int:
    return Book.all().count()
"#;

/// A program that declares a table and whose run never reads or writes it.
const NEVER_TOUCHED: &str = r#"database library:
    engine: sqlite
    location: "books.sqlite"

table Book:
    key id: Int
    title: String

agent main() -> String:
    return "no table was read"
"#;

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env_remove("CORVID_MODEL")
        .output()
        .unwrap()
}

/// A command's exit status, standard output and standard error.
fn ended(output: &Output) -> (Option<i32>, String, String) {
    (output.status.code(), String::from_utf8_lossy(&output.stdout).trim().to_string(), String::from_utf8_lossy(&output.stderr).trim().to_string())
}

fn run(dir: &Path) -> (Option<i32>, String, String) {
    ended(&corvid(dir, &["run", "main.cor", "--target", "interp"]))
}

fn built(dir: &Path) -> PathBuf {
    dir.join("target").join("bin").join(format!("main{}", std::env::consts::EXE_SUFFIX))
}

/// Build the program as it is now.
fn build(dir: &Path) {
    let (status, out, err) = ended(&corvid(dir, &["build", "main.cor"]));
    assert_eq!(status, Some(0), "corvid build: {out}{err}");
    assert!(built(dir).exists(), "the build made {}", built(dir).display());
}

/// Start the built program in its project, as its user would.
fn start_built(dir: &Path) -> (Option<i32>, String, String) {
    ended(&Command::new(built(dir)).current_dir(dir).env_remove("CORVID_MODEL").output().unwrap())
}

fn migrate(dir: &Path) {
    for step in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--program", "main.cor"][..]] {
        let (status, out, err) = ended(&corvid(dir, step));
        assert_eq!(status, Some(0), "{step:?}: {out}{err}");
    }
}

/// What `corvid run` refuses with, after its name: the words both share.
fn what_run_refuses_with(dir: &Path) -> String {
    let (status, out, err) = run(dir);
    assert_eq!((status, out.as_str()), (Some(1), ""), "corvid run refuses before it runs: {err}");
    let prefix = "error: `corvid run` did not start: ";
    // `corvid run` names the program in the commands it gives; a built
    // program has no source to name, and says the rest in the same words.
    let said = err.strip_prefix(prefix).unwrap_or_else(|| panic!("corvid run did not refuse by name: {err}"));
    said.replace(" --program main.cor`", "`").replace(" main.cor`", "`")
}

/// A column's type changed in the source and no migration holds the
/// change. The built program refuses to start, as `corvid run` does, in
/// the same words under its own name, and nothing of it runs.
#[test]
fn a_built_program_refuses_a_changed_column_no_migration_holds_as_corvid_run_does() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MIGRATED).unwrap();
    migrate(dir.path());
    rusqlite::Connection::open(dir.path().join("books.sqlite"))
        .unwrap()
        .execute("INSERT INTO \"Book\" (\"id\", \"title\", \"kind\", \"revision\") VALUES (1, 'Dune', NULL, 1)", [])
        .unwrap();
    build(dir.path());
    assert_eq!(start_built(dir.path()), (Some(0), "1".to_string(), String::new()), "the migrated program runs when built");

    let changed = MIGRATED.replace("    kind: Option<Genre>\n", "    kind: String\n");
    assert_ne!(changed, MIGRATED);
    std::fs::write(dir.path().join("main.cor"), changed).unwrap();
    build(dir.path());

    let sentence = what_run_refuses_with(dir.path());
    assert!(sentence.contains("column `kind` changes from a JSON-stored type to `String`"), "{sentence}");
    assert_eq!(start_built(dir.path()), (Some(1), String::new(), format!("`main` did not start: {sentence}")), "the built program refuses as corvid run does");
}

/// The check is made at the start whether or not the run would reach a
/// table, and the migrations beside the program are read at each start:
/// the program built before its first migration refuses, saying which
/// commands make the table, and the same built program runs once they
/// have. Nothing was run before the refusal: no database file was made.
#[test]
fn a_built_program_that_never_reads_its_table_starts_once_it_is_migrated() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NEVER_TOUCHED).unwrap();
    build(dir.path());

    let sentence = what_run_refuses_with(dir.path());
    assert!(sentence.starts_with("table `Book` of database `library` does not exist yet; run `corvid migrate plan`"), "{sentence}");
    assert_eq!(start_built(dir.path()), (Some(1), String::new(), format!("`main` did not start: {sentence}")), "the built program refuses as corvid run does");
    assert!(!dir.path().join("books.sqlite").exists(), "asking makes no database");

    migrate(dir.path());
    assert_eq!(run(dir.path()), (Some(0), "no table was read".to_string(), String::new()));
    assert_eq!(start_built(dir.path()), (Some(0), "no table was read".to_string(), String::new()), "the same build runs once migrated");
}

/// A program that declares no table is asked nothing: built, it runs with
/// no database and no migrations beside it.
#[test]
fn a_built_program_with_no_table_runs_with_nothing_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), "agent main() -> Int:\n    return 6 * 7\n").unwrap();
    build(dir.path());
    assert_eq!(start_built(dir.path()), (Some(0), "42".to_string(), String::new()));
    assert!(!dir.path().join("migrations").exists());
}

/// A table in memory can be made by no migration. Both say so and ask for a
/// file; they used to ask for a migration, which was planned, applied, and
/// changed nothing.
#[test]
fn a_table_in_memory_is_refused_with_what_would_help_on_both() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NEVER_TOUCHED.replace("books.sqlite", ":memory:")).unwrap();
    let refused = what_run_refuses_with(dir.path());
    assert!(refused.starts_with("database `library` is kept in memory") && refused.contains("location: \"library.sqlite\""), "{refused}");
    build(dir.path());
    let (status, out, err) = start_built(dir.path());
    assert_eq!((status, out.as_str()), (Some(1), ""), "{err}");
    assert!(err.ends_with(&format!(" did not start: {refused}")), "{err}");
    // What the refusal says to do works.
    std::fs::write(dir.path().join("main.cor"), NEVER_TOUCHED.replace("books.sqlite", "library.sqlite")).unwrap();
    migrate(dir.path());
    assert_eq!(run(dir.path()), (Some(0), "no table was read".to_string(), String::new()));
}
