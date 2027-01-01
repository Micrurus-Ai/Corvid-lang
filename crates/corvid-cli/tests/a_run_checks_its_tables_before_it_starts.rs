//! `corvid run` and `corvid act` start only when each table the program
//! declares is in its database as declared: the check `corvid serve` makes
//! before it listens, in the same words, on the interpreter and in native
//! code alike (`docs/proposals/a-run-checks-its-tables-before-it-starts.md`).
//!
//! A run used to start on whatever the database held. After a column's
//! type changed in the source with no migration, it ran and counted the old
//! table's rows; after a column was renamed, it stopped at the first read
//! and said the column "holds Null", though the column was not there.
//!
//! Each test runs the real `corvid` on one program, with `--target interp`
//! and `--target native`, and compares everything each run said.

use std::path::Path;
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

action count_books() -> Int requires anyone:
    return Book.all().count()

agent main() -> Int:
    return Book.all().count()

test an_empty_shelf_counts_none:
    assert main() == 0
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
        .env("CORVID_CSRF_SECRET", "0123456789abcdef0123456789abcdef0123456789abcdef")
        .env_remove("CORVID_MODEL")
        .output()
        .unwrap()
}

/// A command's exit status, standard output and standard error.
fn ended(output: &Output) -> (Option<i32>, String, String) {
    (output.status.code(), String::from_utf8_lossy(&output.stdout).trim().to_string(), String::from_utf8_lossy(&output.stderr).trim().to_string())
}

fn run(dir: &Path, target: &str) -> (Option<i32>, String, String) {
    ended(&corvid(dir, &["run", "main.cor", "--target", target]))
}

fn act(dir: &Path) -> (Option<i32>, String, String) {
    ended(&corvid(dir, &["act", "count_books", "--file", "main.cor"]))
}

/// A project holding `MIGRATED`, its migration planned and applied, and one
/// book stored.
fn migrated_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MIGRATED).unwrap();
    migrate(dir.path());
    rusqlite::Connection::open(dir.path().join("books.sqlite"))
        .unwrap()
        .execute("INSERT INTO \"Book\" (\"id\", \"title\", \"kind\", \"revision\") VALUES (1, 'Dune', NULL, 1)", [])
        .unwrap();
    dir
}

fn migrate(dir: &Path) {
    for step in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--program", "main.cor"][..]] {
        let (status, out, err) = ended(&corvid(dir, step));
        assert_eq!(status, Some(0), "{step:?}: {out}{err}");
    }
}

/// What `corvid serve` says after "did not start: " when it refuses.
fn what_serve_refuses_with(dir: &Path) -> String {
    let (status, _, err) = ended(&corvid(dir, &["serve", "main.cor", "--listen", "127.0.0.1:0"]));
    assert_ne!(status, Some(0), "corvid serve refuses to start: {err}");
    let prefix = "error: `corvid serve` did not start: ";
    let at = err.find(prefix).unwrap_or_else(|| panic!("corvid serve did not refuse by name: {err}"));
    err[at + prefix.len()..].to_string()
}

/// The books the database holds.
fn stored_books(dir: &Path) -> i64 {
    rusqlite::Connection::open(dir.join("books.sqlite")).unwrap().query_row("SELECT count(*) FROM \"Book\"", [], |row| row.get(0)).unwrap()
}

/// A column's type changed in the source and no migration holds the
/// change. `corvid migrate plan` refuses it. A run used to start anyway and
/// count the rows of the table as it was. It refuses to start, on both
/// engines in the same words, which are `corvid serve`'s, and `corvid act`
/// refuses with them too. `corvid test` has a database of its own, made
/// from the declarations, and runs.
#[test]
fn a_run_refuses_a_changed_column_no_migration_holds_alike_on_both_engines() {
    let dir = migrated_project();
    assert_eq!(run(dir.path(), "interp"), (Some(0), "1".to_string(), String::new()), "the migrated program runs");

    let changed = MIGRATED.replace("    kind: Option<Genre>\n", "    kind: String\n");
    assert_ne!(changed, MIGRATED);
    std::fs::write(dir.path().join("main.cor"), changed).unwrap();

    let sentence = "the program declares changes no migration holds yet: database `library`: table `Book`: column `kind` changes from a JSON-stored type to `String`, which does not convert every stored value exactly; add a new column, fill it from this one, then retire this one; change the declarations as directed, then run `corvid migrate plan main.cor`";
    let interpreted = run(dir.path(), "interp");
    assert_eq!(interpreted, (Some(1), String::new(), format!("error: `corvid run` did not start: {sentence}")), "the interpreter");
    assert_eq!(run(dir.path(), "native"), interpreted, "native code refuses as the interpreter does");
    assert_eq!(what_serve_refuses_with(dir.path()), sentence, "the words are corvid serve's");
    assert_eq!(act(dir.path()), (Some(1), String::new(), format!("error: `corvid act` did not start: {sentence}")), "corvid act");

    // A test never opens the application's database, so it is not stopped.
    let (status, out, err) = ended(&corvid(dir.path(), &["test", "main.cor"]));
    assert_eq!(status, Some(0), "corvid test: {out}{err}");
    assert!(out.contains("1 passed, 0 failed"), "{out}");

    // With the declaration put back, the program runs on both again.
    std::fs::write(dir.path().join("main.cor"), MIGRATED).unwrap();
    assert_eq!(run(dir.path(), "interp"), (Some(0), "1".to_string(), String::new()));
    assert_eq!(run(dir.path(), "native").0, Some(0));
    assert_eq!(act(dir.path()), (Some(0), "1".to_string(), String::new()));
}

/// A column was renamed in the source without saying so, and nothing was
/// migrated: the database has no column of the new name. A run used to
/// stop at its first read and say the column "holds Null". It refuses to
/// start, and says the column is not there and which commands add it.
#[test]
fn a_run_calls_an_absent_column_absent_alike_on_both_engines() {
    let dir = migrated_project();
    let renamed = MIGRATED.replace("    kind: Option<Genre>\n", "    category: String\n");
    assert_ne!(renamed, MIGRATED);
    std::fs::write(dir.path().join("main.cor"), renamed).unwrap();

    let sentence = "table `Book` of database `library` has no column `category` yet; run `corvid migrate plan main.cor`, review the migration it writes, then `corvid migrate up --program main.cor`";
    let interpreted = run(dir.path(), "interp");
    assert_eq!(interpreted, (Some(1), String::new(), format!("error: `corvid run` did not start: {sentence}")), "the interpreter");
    assert!(!interpreted.2.contains("Null"), "an absent column holds nothing to describe: {}", interpreted.2);
    assert_eq!(run(dir.path(), "native"), interpreted, "native code refuses as the interpreter does");
    assert_eq!(what_serve_refuses_with(dir.path()), sentence, "the words are corvid serve's");
    assert_eq!(act(dir.path()), (Some(1), String::new(), format!("error: `corvid act` did not start: {sentence}")), "corvid act");
}

/// The check is made at the start whether or not the run would reach a
/// table: a program that declares one starts only when it is there. The
/// first run of a new program says which commands make the table, they
/// work as written, and then the program runs on both engines. Nothing was
/// run before the refusal: no database file was made.
#[test]
fn a_program_that_never_reads_its_table_still_starts_only_once_it_is_migrated() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NEVER_TOUCHED).unwrap();

    let interpreted = run(dir.path(), "interp");
    assert_eq!(interpreted.0, Some(1), "{interpreted:?}");
    assert_eq!(interpreted.1, "", "nothing of the program ran");
    assert!(
        interpreted.2.starts_with("error: `corvid run` did not start: table `Book` of database `library` does not exist yet; run `corvid migrate plan main.cor`, review the migration it writes, then `corvid migrate up --program main.cor`\ndatabase `library` has no file at "),
        "{}",
        interpreted.2
    );
    assert_eq!(run(dir.path(), "native"), interpreted, "native code refuses as the interpreter does");
    assert!(!dir.path().join("books.sqlite").exists(), "asking makes no database");

    migrate(dir.path());
    assert_eq!(run(dir.path(), "interp"), (Some(0), "no table was read".to_string(), String::new()));
    assert_eq!(run(dir.path(), "native").1, "no table was read");
    assert_eq!(stored_books(dir.path()), 0);
}

/// A program that declares no table is asked nothing: it runs with no
/// database and no migrations beside it.
#[test]
fn a_program_with_no_table_runs_with_nothing_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), "agent main() -> Int:\n    return 6 * 7\n").unwrap();
    assert_eq!(run(dir.path(), "interp"), (Some(0), "42".to_string(), String::new()));
    assert!(!dir.path().join("migrations").exists());
}
