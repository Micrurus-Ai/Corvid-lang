//! A key the table numbers (`docs/proposals/a-key-the-table-numbers.md`).
//!
//! `key id: Int numbered` makes the table give each new row its number,
//! and `Card.add(...)` stores a row without one. These tests run `corvid`
//! as a person would: plan and apply the migration, then run the program.
//! They hold that a number is never given twice, that `add` is as plain
//! as the table allows, that a field's rule still holds, that a replay
//! sees the same number, and that each misuse is refused with what to
//! write.

use std::path::Path;
use std::process::{Command, Output};

const BOARD: &str = r#"database board:
    engine: sqlite
    location: "board.sqlite"

table Card in board:
    key id: Int numbered
    title: String where len_between(1, 40)
    column: String
"#;

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"board\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), source).unwrap();
    dir
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// A project with its table created.
fn migrated(source: &str) -> tempfile::TempDir {
    let dir = project(source);
    for step in [&["migrate", "plan"][..], &["migrate", "up"][..]] {
        let ran = corvid(dir.path(), step);
        assert!(ran.status.success(), "corvid {}: {}", step.join(" "), said(&ran));
    }
    dir
}

fn run(dir: &Path) -> Output {
    corvid(dir, &["run", "--target", "interp"])
}

#[test]
fn a_number_is_never_given_twice() {
    let dir = migrated(&format!(
        "{BOARD}\nagent main() -> String:\n    first = Card.add(\"Design\", \"To do\")\n    second = Card.add(\"Write\", \"To do\")\n    gone = Card.delete(second)\n    third = Card.add(\"Ship\", \"To do\")\n    return first.id.to_string() + \", \" + second.id.to_string() + \", \" + third.id.to_string() + \"; \" + Card.all().count().to_string() + \" cards\"\n"
    ));
    let migration = std::fs::read_to_string(dir.path().join("migrations").join("001_create_card.sql")).unwrap();
    assert!(migration.contains("\"id\" INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL"), "{migration}");

    // The second card is deleted, and its number is not given to the third.
    let first = run(dir.path());
    assert!(first.status.success(), "{}", said(&first));
    assert!(said(&first).contains("1, 2, 3; 2 cards"), "{}", said(&first));
    // A later run carries on from where the table left off.
    let again = run(dir.path());
    assert!(said(&again).contains("4, 5, 6; 4 cards"), "{}", said(&again));
}

#[test]
fn add_returns_the_row_and_a_table_with_a_unique_rule_returns_a_result() {
    let unique = BOARD.replace("    column: String\n", "    column: String\n    unique title\n");
    let dir = migrated(&format!(
        "{unique}\nagent tried(title: String) -> String:\n    return match Card.add(title, \"To do\"):\n        Ok(card) -> \"card \" + card.id.to_string()\n        Err(Taken(holder)) -> \"taken by card \" + holder.id.to_string()\n\nagent main() -> String:\n    return tried(\"Design\") + \"; \" + tried(\"Design\") + \"; \" + tried(\"Write\")\n"
    ));
    let ran = run(dir.path());
    assert!(ran.status.success(), "{}", said(&ran));
    // A number is never given twice, and one may be skipped: the refused
    // row used up 2, as a sequence does in any database.
    assert!(said(&ran).contains("card 1; taken by card 1; card 3"), "{}", said(&ran));

    // Without a `unique` rule nothing can refuse a new row, so `add` is the
    // row itself and matching on it as a `Result` does not compile.
    let plain = project(&format!(
        "{BOARD}\nagent main() -> String:\n    return match Card.add(\"Design\", \"To do\"):\n        Ok(card) -> \"stored\"\n        Err(_) -> \"refused\"\n"
    ));
    let checked = corvid(plain.path(), &["check"]);
    assert!(!checked.status.success(), "{}", said(&checked));
}

#[test]
fn a_fields_rule_holds_for_a_row_that_is_added() {
    let dir = migrated(&format!("{BOARD}\nagent main() -> Int:\n    card = Card.add(\"\", \"To do\")\n    return card.id\n"));
    let ran = run(dir.path());
    let out = said(&ran);
    assert!(!ran.status.success(), "an empty title breaks the field's rule: {out}");
    assert!(out.contains("`Card.title`: Write text of 1 to 40 characters (this value is \"\", which `len_between(1, 40)` refuses)"), "{out}");
    // The rule is held before the database is asked, so nothing was
    // stored and no number was used: the next row is the first.
    std::fs::write(dir.path().join("src").join("main.cor"), format!("{BOARD}\nagent main() -> Int:\n    card = Card.add(\"Design\", \"To do\")\n    return card.id\n")).unwrap();
    let next = run(dir.path());
    assert!(said(&next).trim_end().ends_with('1'), "{}", said(&next));
}

#[test]
fn a_replay_sees_the_number_the_run_was_given() {
    let dir = migrated(&format!("{BOARD}\nagent main() -> String:\n    card = Card.add(\"Design\", \"To do\")\n    return \"card \" + card.id.to_string()\n"));
    // Two runs, so the second is given the number 2.
    assert!(run(dir.path()).status.success());
    let second = run(dir.path());
    assert!(said(&second).contains("card 2"), "{}", said(&second));
    let traces = dir.path().join("target").join("trace");
    let mut recorded: Vec<_> = std::fs::read_dir(&traces).unwrap_or_else(|e| panic!("{}: {e}", traces.display())).flatten().map(|entry| entry.path()).collect();
    recorded.sort();
    let last = recorded.last().expect("the run recorded a trace");
    // The database is removed: a replay opens none, and still sees 2.
    std::fs::remove_file(dir.path().join("board.sqlite")).unwrap();
    let replayed = corvid(dir.path(), &["replay", last.to_str().unwrap()]);
    assert!(replayed.status.success(), "{}", said(&replayed));
    assert!(said(&replayed).contains("card 2"), "{}", said(&replayed));
}

#[test]
fn each_misuse_is_refused_with_what_to_write() {
    let refused = |source: &str| {
        let dir = project(source);
        let checked = corvid(dir.path(), &["check"]);
        assert!(!checked.status.success(), "should not compile:\n{source}\n{}", said(&checked));
        said(&checked)
    };
    let database = "database board:\n    engine: sqlite\n    location: \"board.sqlite\"\n\n";

    let not_the_key = refused(&format!("{database}table Card in board:\n    key id: Int\n    position: Int numbered\n"));
    assert!(not_the_key.contains("E0618") && not_the_key.contains("it is not the table's key"), "{not_the_key}");

    let not_an_int = refused(&format!("{database}table Card in board:\n    key slug: String numbered\n    title: String\n"));
    assert!(not_an_int.contains("E0618") && not_an_int.contains("a numbered key is an `Int`"), "{not_an_int}");

    let several = refused(&format!("{database}table Card in board:\n    key board: Int\n    key id: Int numbered\n    title: String\n"));
    assert!(several.contains("E0618") && several.contains("a numbered key stands alone"), "{several}");

    let insert = refused(&format!("{BOARD}\nagent main(card: Card) -> Int:\n    stored = Card.insert(card)\n    return 1\n"));
    assert!(insert.contains("E0619") && insert.contains("Card.add(...)"), "{insert}");
    // The sentence reads as one: it once ended "added without one: `Card`".
    assert!(insert.contains("`Card` numbers its own rows, so a row is added without a number"), "{insert}");

    let add = refused(&format!("{database}table Note in board:\n    key id: Int\n    text: String\n\nagent main() -> Int:\n    stored = Note.add(\"hello\")\n    return 1\n"));
    assert!(add.contains("E0619") && add.contains("Note.insert(row)"), "{add}");
    assert!(add.contains("`add` is for a table that numbers its rows, and `Note` does not"), "{add}");
}

/// The board on PostgreSQL, in the schema `CORVID_TEST_NUMBERED_URL` names.
fn postgres_board(key: &str) -> String {
    format!(
        "database board:\n    engine: postgres\n    location: env(\"CORVID_TEST_NUMBERED_URL\")\n    tls: disabled\n    connections: 2\n\ntable Card in board:\n    {key}\n    title: String where len_between(1, 40)\n    column: String\n"
    )
}

/// The newest migration `corvid migrate plan` wrote.
fn newest_migration(dir: &Path) -> String {
    let mut written: Vec<_> = std::fs::read_dir(dir.join("migrations")).unwrap().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|e| e == "sql")).collect();
    written.sort();
    std::fs::read_to_string(written.last().expect("a migration")).unwrap()
}

/// On PostgreSQL, when `CORVID_TEST_POSTGRES_URL` and
/// `CORVID_TEST_POSTGRES_SCRATCH_URL` are set: the migration creates the
/// key as an identity column, a deleted row's number is not given again,
/// a later run carries on, a key no longer `numbered` stops numbering, and
/// numbering the stored table again is refused by the planner.
#[test]
fn on_postgresql_migrations_create_the_numbered_key_and_stop_numbering() {
    let (Ok(base), Ok(_)) = (std::env::var("CORVID_TEST_POSTGRES_URL"), std::env::var("CORVID_TEST_POSTGRES_SCRATCH_URL")) else {
        eprintln!("skipping: set CORVID_TEST_POSTGRES_URL and CORVID_TEST_POSTGRES_SCRATCH_URL to run a numbered key on PostgreSQL");
        return;
    };
    let schema = format!("corvid_numbered_{}", std::process::id());
    let mut admin = postgres::Client::connect(&base, postgres::NoTls).expect("connect to the test database");
    admin.batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}")).unwrap();
    let separator = if base.contains('?') { '&' } else { '?' };
    std::env::set_var("CORVID_TEST_NUMBERED_URL", format!("{base}{separator}options=-csearch_path%3D{schema}"));
    let plan = |dir: &Path| corvid(dir, &["migrate", "plan", "--scratch", "CORVID_TEST_POSTGRES_SCRATCH_URL"]);

    let numbered = postgres_board("key id: Int numbered");
    let dir = project(&format!(
        "{numbered}\nagent main() -> String:\n    first = Card.add(\"Design\", \"To do\")\n    second = Card.add(\"Write\", \"To do\")\n    gone = Card.delete(second)\n    third = Card.add(\"Ship\", \"To do\")\n    return first.id.to_string() + \", \" + second.id.to_string() + \", \" + third.id.to_string() + \"; \" + Card.all().count().to_string() + \" cards\"\n"
    ));
    let planned = plan(dir.path());
    assert!(planned.status.success(), "{}", said(&planned));
    let migration = newest_migration(dir.path());
    assert!(migration.contains("\"id\" bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY NOT NULL"), "{migration}");
    let applied = corvid(dir.path(), &["migrate", "up"]);
    assert!(applied.status.success(), "{}", said(&applied));

    let first = run(dir.path());
    assert!(said(&first).contains("1, 2, 3; 2 cards"), "{}", said(&first));
    let again = run(dir.path());
    assert!(said(&again).contains("4, 5, 6; 4 cards"), "{}", said(&again));

    // The key is no longer numbered: the identity goes, the rows stay.
    std::fs::write(dir.path().join("src").join("main.cor"), format!("{}\nagent main() -> Int:\n    return Card.all().count()\n", postgres_board("key id: Int"))).unwrap();
    let planned = plan(dir.path());
    assert!(planned.status.success(), "{}", said(&planned));
    assert!(newest_migration(dir.path()).contains("ALTER TABLE \"Card\" ALTER COLUMN \"id\" DROP IDENTITY;"), "{}", newest_migration(dir.path()));
    let applied = corvid(dir.path(), &["migrate", "up"]);
    assert!(applied.status.success(), "{}", said(&applied));
    assert!(said(&run(dir.path())).trim_end().ends_with('4'), "the rows stay");

    // Numbered again, the stored table could give a deleted row's number.
    std::fs::write(dir.path().join("src").join("main.cor"), format!("{numbered}\nagent main() -> Int:\n    return Card.all().count()\n")).unwrap();
    let refused = plan(dir.path());
    assert!(!refused.status.success(), "{}", said(&refused));
    assert!(said(&refused).contains("key `id` is declared `numbered`, and the stored table does not number its rows"), "{}", said(&refused));
    admin.batch_execute(&format!("DROP SCHEMA {schema} CASCADE")).unwrap();
}

#[test]
fn a_table_created_before_its_key_was_numbered_is_refused_by_name() {
    let plain = BOARD.replace("key id: Int numbered", "key id: Int");
    let dir = migrated(&format!("{plain}\nagent main() -> Int:\n    return Card.all().count()\n"));
    // The source now says `numbered`; the stored table was made without it.
    std::fs::write(dir.path().join("src").join("main.cor"), format!("{BOARD}\nagent main() -> Int:\n    card = Card.add(\"Design\", \"To do\")\n    return card.id\n")).unwrap();
    let ran = run(dir.path());
    let out = said(&ran);
    assert!(!ran.status.success(), "{out}");
    // The run does not start: the migrations do not hold the change, and
    // the refusal names the table and the key and says what to declare.
    // The operation's own refusal, for a table that changes under a running
    // program, is held in `corvid-driver`'s `a_numbered_key_on_every_engine`.
    assert!(
        out.contains("`corvid run` did not start: the program declares changes no migration holds yet: database `board`: table `Card`: key `id` is declared `numbered`, and the stored table does not number its rows"),
        "{out}"
    );
    assert!(out.contains("create a new table whose key is `numbered`; change the declarations as directed, then run `corvid migrate plan`"), "{out}");
}
