//! A test has a database of its own
//! (`docs/proposals/a-test-has-a-database-of-its-own.md`).
//!
//! `corvid test` ran a test's table operations against the database the
//! application uses: a test that added a row, run twice, left two rows in
//! a person's data. Three AI testers building their own applications met
//! it on one day (market readiness item 157). These tests run `corvid` as
//! a person would and hold that the application's database is not
//! touched, that each test starts from the declared tables with no rows,
//! and that a table on Postgres is refused and not run somewhere else.

use std::path::Path;
use std::process::{Command, Output};

const SHED: &str = r#"database shed:
    engine: sqlite
    location: "shed.sqlite"

table Loan in shed:
    key id: Int numbered
    item: String where len_between(1, 60)

agent lend(item: String) -> Int:
    return Loan.add(item).id

agent main() -> String:
    return Loan.all().count().to_string() + " loans"
"#;

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"shed\"\nversion = \"0.1.0\"\n").unwrap();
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

fn passes(dir: &Path) -> String {
    let ran = corvid(dir, &["test"]);
    let said = said(&ran);
    assert!(ran.status.success(), "{said}");
    said
}

#[test]
fn a_test_that_adds_a_row_leaves_the_applications_database_as_it_was() {
    let dir = project(&format!("{SHED}\ntest lending_adds_a_loan:\n    assert lend(\"Tent\") == 1\n"));
    for step in [&["migrate", "plan"][..], &["migrate", "up"][..]] {
        let ran = corvid(dir.path(), step);
        assert!(ran.status.success(), "{step:?}: {}", said(&ran));
    }
    // The application has one loan of its own.
    let database = dir.path().join("shed.sqlite");
    rusqlite::Connection::open(&database).unwrap().execute("insert into \"Loan\" (item, revision) values ('Ladder', 1)", []).unwrap();
    let before = std::fs::read(&database).unwrap();

    // Run twice: the test's own first row is numbered 1 both times, which
    // it could not be in a database that kept the row before.
    assert!(passes(dir.path()).contains("1 passed"));
    assert!(passes(dir.path()).contains("1 passed"));

    assert_eq!(std::fs::read(&database).unwrap(), before, "the application's database is byte for byte what it was");
    let ran = corvid(dir.path(), &["run", "--target", "interp"]);
    assert!(said(&ran).contains("1 loans"), "the application still sees its own one loan: {}", said(&ran));
}

#[test]
fn a_test_runs_before_any_migration_is_planned_and_makes_no_database() {
    let dir = project(&format!("{SHED}\ntest lending_adds_a_loan:\n    assert lend(\"Tent\") == 1\n"));
    assert!(passes(dir.path()).contains("1 passed"));
    assert!(!dir.path().join("shed.sqlite").exists(), "a test does not create the application's database");
}

#[test]
fn each_test_starts_from_no_rows_whatever_the_one_before_did() {
    let source = format!(
        "{SHED}\n\
         agent lent_after(item: String) -> Int:\n    added = lend(item)\n    return Loan.all().count()\n\n\
         test the_first_adds_two:\n    one = lend(\"Tent\")\n    assert lent_after(\"Stove\") == 2\n\n\
         test the_second_starts_empty:\n    assert Loan.all().count() == 0\n\n\
         test the_third_numbers_from_one:\n    assert lend(\"Kayak\") == 1\n"
    );
    let dir = project(&source);
    assert!(passes(dir.path()).contains("3 passed"));
}

#[test]
fn a_rule_a_conflict_and_several_writes_together_behave_as_in_the_application() {
    let source = format!(
        "{SHED}\n\
         agent renamed_twice() -> String:\n    first = Loan.add(\"Tent\")\n    saved = Loan.save(Loan {{ item: \"Big tent\", ..first }})\n    return match Loan.save(Loan {{ item: \"Old tent\", ..first }}):\n        Ok(_) -> \"overwrote\"\n        Err(_) -> \"conflict\"\n\n\
         agent both_or_neither() -> Result<Int, Conflict<Loan>>:\n    one = Loan.add(\"Stove\")\n    atomic:\n        a = Loan.save(Loan {{ item: \"Stove A\", ..one }})?\n        b = Loan.save(Loan {{ item: \"Stove B\", ..one }})?\n    return Ok(1)\n\n\
         agent stove_name() -> String:\n    tried = both_or_neither()\n    return match Loan.get(1):\n        Some(loan) -> loan.item\n        None -> \"gone\"\n\n\
         test a_stale_save_is_a_conflict:\n    assert renamed_twice() == \"conflict\"\n\n\
         test a_failed_block_undoes_its_first_write:\n    assert stove_name() == \"Stove\"\n"
    );
    let dir = project(&source);
    assert!(passes(dir.path()).contains("2 passed"));
}

#[test]
fn a_table_on_postgres_is_refused_and_not_run_against_the_application() {
    let source = "database shop:\n    engine: postgres\n    location: env(\"SHOP_DATABASE_URL\")\n    tls: required\n    connections: 2\n\n\
                  table Order in shop:\n    key id: Int\n    item: String\n\n\
                  agent orders() -> Int:\n    return Order.all().count()\n\n\
                  test there_are_no_orders:\n    assert orders() == 0\n";
    let dir = project(source);
    // A location is set, and points nowhere: the refusal comes before any connection.
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("test")
        .current_dir(dir.path())
        .env("SHOP_DATABASE_URL", "postgres://nobody@127.0.0.1:1/none")
        .output()
        .unwrap();
    let said = said(&ran);
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains("A test does not run against the application's database"), "{said}");
    assert!(said.contains("a test database for Postgres is not built yet"), "{said}");
}
