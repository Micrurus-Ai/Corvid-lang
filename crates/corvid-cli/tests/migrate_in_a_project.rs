//! Inside a project, `corvid migrate plan` and `corvid migrate up` work
//! with no arguments, on the program's own database (market readiness,
//! items 59 and 60; found by the dry run of the outsider brief).
//!
//! `migrate plan` used to need the source file, where `check`, `run` and
//! `test` do not. `migrate up` used to run against `target/corvid.sqlite`
//! whatever the program declared, find no migrations and report success,
//! leaving the program's table missing.

use std::path::Path;
use std::process::{Command, Output};

const DESK: &str = "database desk:\n    engine: sqlite\n    location: \"desk.sqlite\"\n\ntable Ticket in desk:\n    key id: Int\n    customer: String\n\nagent main() -> Int:\n    saved = Ticket.insert(Ticket(1, \"Ada\"))\n    return Ticket.all().count()\n";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir).args(args).env_remove("CORVID_MODEL").output().unwrap()
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn project(tmp: &Path, source: &str) -> std::path::PathBuf {
    let created = corvid(tmp, &["new", "desk"]);
    assert!(created.status.success(), "{}", said(&created));
    let project = tmp.join("desk");
    std::fs::write(project.join("src/main.cor"), source).unwrap();
    project
}

#[test]
fn the_commands_the_missing_table_message_gives_work_as_written() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path(), DESK);

    // Before migrating, the run says what to do.
    let before = corvid(&project, &["run", "--target", "interp"]);
    assert!(!before.status.success());
    let message = said(&before);
    assert!(message.contains("`corvid migrate plan`") && message.contains("`corvid migrate up`"), "{message}");

    // Those two commands, typed as the message gives them.
    let plan = corvid(&project, &["migrate", "plan"]);
    assert!(plan.status.success(), "{}", said(&plan));
    assert!(project.join("migrations/001_create_ticket.sql").is_file(), "{}", said(&plan));
    // The file is committed, so it names its source by its place in the
    // project and never by where the project is on this machine.
    let planned = std::fs::read_to_string(project.join("migrations/001_create_ticket.sql")).unwrap();
    let first = planned.lines().next().unwrap();
    assert!(first.contains("from src/main.cor."), "{first}");
    assert!(!first.contains(tmp.path().to_str().unwrap()), "{first}");

    let up = corvid(&project, &["migrate", "up", "--details"]);
    assert!(up.status.success(), "{}", said(&up));
    let up = said(&up);
    assert!(up.contains("database: desk.sqlite") && !up.contains("target/corvid.sqlite"), "the program's own database: {up}");
    assert!(up.contains("migrations_found: 1"), "{up}");

    // The table is there: the program runs.
    let after = corvid(&project, &["run", "--target", "interp"]);
    assert!(after.status.success(), "{}", said(&after));
    assert_eq!(String::from_utf8_lossy(&after.stdout).trim(), "1");

    // `status` reads the same database.
    let status = said(&corvid(&project, &["migrate", "status", "--details"]));
    assert!(status.contains("database: desk.sqlite"), "{status}");
}

/// A database named on the command line is the one used, and a project
/// whose program declares none keeps the default file, by name.
#[test]
fn a_named_database_wins_and_a_program_with_none_keeps_the_default() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path(), DESK);
    let named = said(&corvid(&project, &["migrate", "up", "--details", "--database", "other.sqlite"]));
    assert!(named.contains("database: other.sqlite"), "{named}");

    let tmp = tempfile::tempdir().unwrap();
    let plain = project_without_a_database(tmp.path());
    let up = corvid(&plain, &["migrate", "up", "--details"]);
    assert!(up.status.success(), "{}", said(&up));
    assert!(said(&up).contains("database: target/corvid.sqlite"), "{}", said(&up));
}

fn project_without_a_database(tmp: &Path) -> std::path::PathBuf {
    project(tmp, "agent main() -> Int:\n    return 1\n")
}

/// Outside a project there is no program to find, and `plan` says what
/// to pass.
#[test]
fn outside_a_project_plan_says_what_to_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let plan = corvid(tmp.path(), &["migrate", "plan"]);
    assert!(!plan.status.success());
    let message = said(&plan);
    assert!(message.contains("pass a source file") && message.contains("project"), "{message}");
}
