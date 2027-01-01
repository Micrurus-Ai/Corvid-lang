//! `corvid serve` refuses to start while a table the program declares is
//! not in its database: a table is created by a migration, and a program
//! started before its migrations were applied used to listen and answer
//! the first request that touched the table with a failure. Each test
//! runs the real `corvid`.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

const DESK: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: String
    subject: String

table Note:
    key id: String
    text: String

traces: none

server desk_api:
    route GET "/tickets" -> json Int:
        return Ticket.all().length()
"#;

fn corvid(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Start `corvid serve` where it must refuse, and return what it said.
/// A server that starts instead is stopped after a short wait and fails
/// the test, so the test can never wait on it.
fn refused_start(dir: &Path) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(SERVE)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let waited = std::time::Instant::now();
    let stopped = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if waited.elapsed() > std::time::Duration::from_secs(20) {
            let _ = child.kill();
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let out = child.wait_with_output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(stopped, "`corvid serve` started, and was still running after 20 seconds: {said}");
    assert!(!out.status.success(), "{said}");
    said
}

const SERVE: [&str; 4] = ["serve", "main.cor", "--listen", "127.0.0.1:0"];

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DESK).unwrap();
    dir
}

#[test]
fn serve_refuses_to_start_until_the_tables_are_migrated() {
    let dir = project();
    // No migration was applied: it stops, naming each table, its database
    // and the commands, and never says it listens.
    let said = refused_start(dir.path());
    assert!(said.contains("`corvid serve` did not start: 2 tables do not exist in their databases yet"), "{said}");
    assert!(said.contains("table `Ticket` of database `desk`") && said.contains("table `Note` of database `desk`"), "{said}");
    assert!(said.contains("run `corvid migrate plan main.cor`, review the migration it writes, then `corvid migrate up --program main.cor`"), "{said}");
    assert!(!said.contains("listening on"), "{said}");

    // The commands it names are the ones that let it start.
    let (planned, said) = corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    let (applied, said) = corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    assert!(applied, "{said}");

    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(SERVE).current_dir(dir.path()).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let answer = serve_support::request(port, "GET", "/tickets", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    let (status, _, count) = answer.expect("the server answers");
    assert_eq!((status, count), (200, serde_json::json!(0)));
}

/// One table of several missing is named alone, in one line.
#[test]
fn one_missing_table_is_named_alone() {
    let dir = project();
    let (planned, said) = corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    let (applied, said) = corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    assert!(applied, "{said}");
    // The program gains a table after its database was migrated.
    std::fs::write(dir.path().join("main.cor"), format!("{DESK}\ntable Reply:\n    key id: String\n    text: String\n")).unwrap();

    let said = refused_start(dir.path());
    assert!(said.contains("`corvid serve` did not start: table `Reply` of database `desk` does not exist yet; run `corvid migrate plan main.cor`"), "{said}");
    assert!(!said.contains("`Ticket`") && !said.contains("`Note`"), "{said}");
}

/// A column added in the source, with its migration not applied, used to
/// let the server start: reads answered, and the first write was a `500`
/// whose log named a missing column and no migration (an AI tester's
/// report, 2026-12-16). It refuses to start, names the table and the
/// column, and the commands it names are the ones that let it start.
#[test]
fn a_column_added_in_source_and_not_migrated_refuses_the_start() {
    let dir = project();
    let (planned, said) = corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    let (applied, said) = corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    assert!(applied, "{said}");
    // The program's `Ticket` gains a column after its database was migrated.
    let grown = DESK.replace("    subject: String\n", "    subject: String\n    note: Option<String>\n");
    assert_ne!(grown, DESK);
    std::fs::write(dir.path().join("main.cor"), grown).unwrap();

    let said = refused_start(dir.path());
    assert!(
        said.contains("`corvid serve` did not start: table `Ticket` of database `desk` has no column `note` yet; run `corvid migrate plan main.cor`, review the migration it writes, then `corvid migrate up --program main.cor`"),
        "{said}"
    );
    assert!(!said.contains("listening on"), "{said}");

    let (planned, said) = corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    let (applied, said) = corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    assert!(applied, "{said}");
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(SERVE).current_dir(dir.path()).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let answer = serve_support::request(port, "GET", "/tickets", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(answer.expect("the server answers").0, 200);
}

/// The files and database agree, but a stored customer name cannot
/// always become a number. Keep the planner's full reason for comparison.
fn changed_customer() -> (tempfile::TempDir, String) {
    let dir = project();
    let file = dir.path().join("main.cor");
    let source = DESK.replace("subject: String", "customer: String");
    std::fs::write(&file, &source).unwrap();
    for args in [vec!["migrate", "plan", "main.cor"], vec!["migrate", "up", "--program", "main.cor"]] {
        let (ok, said) = corvid(dir.path(), &args);
        assert!(ok, "{said}");
    }
    rusqlite::Connection::open(dir.path().join("desk.sqlite"))
        .unwrap()
        .execute("INSERT INTO Ticket (id, customer, revision) VALUES ('1', 'Anna', 1)", [])
        .unwrap();
    std::fs::write(file, source.replace("customer: String", "customer: Int")).unwrap();
    let (ok, said) = corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    assert!(!ok, "{said}");
    let reason = said.lines().find_map(|line| line.strip_prefix("refused: ")).unwrap();
    assert!(reason.contains("Ticket") && reason.contains("customer") && reason.contains("does not convert"), "{said}");
    (dir, reason.to_owned())
}

fn check_migration_refusal(action: &str) {
    let (dir, reason) = changed_customer();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["migrate", action, "--program", "main.cor"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains(&reason) && said.contains("run `corvid migrate plan main.cor`"), "{said}");
    assert!(!said.contains("up to date"), "{said}");
}

#[test]
fn up_refuses_an_unplanned_type_change() {
    check_migration_refusal("up");
}

#[test]
fn status_refuses_an_unplanned_type_change() {
    check_migration_refusal("status");
}

#[test]
fn serve_refuses_an_unplanned_type_change() {
    let (dir, reason) = changed_customer();
    let said = refused_start(dir.path());
    assert!(said.contains("`corvid serve` did not start") && said.contains(&reason), "{said}");
    assert!(said.contains("run `corvid migrate plan main.cor`") && !said.contains("listening on"), "{said}");
}

#[test]
fn up_applies_existing_files_but_does_not_write_an_unplanned_change() {
    let dir = project();
    let dir = dir.path();
    let (ok, said) = corvid(dir, &["migrate", "plan", "main.cor"]);
    assert!(ok, "{said}");
    let grown = DESK.replace("subject: String", "subject: String\n    note: Option<String>");
    std::fs::write(dir.join("main.cor"), grown).unwrap();
    let up = ["migrate", "up", "--program", "main.cor", "--details"];
    let (ok, said) = corvid(dir, &up);
    assert!(!ok && said.contains("Ticket") && said.contains("note") && said.contains("applied_count: 1"), "{said}");
    assert_eq!(std::fs::read_dir(dir.join("migrations")).unwrap().count(), 1);
    let (ok, said) = corvid(dir, &["migrate", "plan", "main.cor"]);
    assert!(ok, "{said}");
    let (ok, said) = corvid(dir, &up);
    assert!(ok && said.contains("applied_count: 2"), "{said}");
}

#[test]
fn a_database_without_tables_still_counts_when_locating_migrations() {
    let dir = project();
    let dir = dir.path();
    let source = DESK.replace("table Ticket:", "database archive:\n    engine: sqlite\n    location: \"archive.sqlite\"\n\ntable Ticket in desk:")
        .replace("table Note:", "table Note in desk:");
    std::fs::write(dir.join("main.cor"), source).unwrap();
    let (ok, said) = corvid(dir, &["migrate", "plan", "main.cor"]);
    assert!(ok && dir.join("migrations/desk").is_dir(), "{said}");
    for action in ["up", "status"] {
        let (ok, said) = corvid(dir, &["migrate", action, "--program", "main.cor"]);
        assert!(ok, "{said}");
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(SERVE).current_dir(dir).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let response = serve_support::request(port, "GET", "/tickets", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(response.unwrap().0, 200);
}
