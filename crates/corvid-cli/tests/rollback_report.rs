//! The first line tells a person what happened. The fields below it are
//! printed with `--details`, for scripts, as `migrate status` and
//! `migrate up` print theirs.
use std::path::Path;
use std::process::Command;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let migrations = dir.path().join("migrations");
    std::fs::create_dir_all(migrations.join("down")).unwrap();
    std::fs::write(migrations.join("001_ticket.sql"), "CREATE TABLE ticket(id INTEGER);").unwrap();
    dir
}

fn migrate(dir: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(dir)
        .args(["migrate"])
        .args(args)
        .args(["--database", "desk.sqlite"])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn rollback_reports_the_result_before_its_fields() {
    let dir = project();
    let dir = dir.path();
    let rollback = dir.join("migrations/down/001_ticket.sql.down.sql");
    migrate(dir, &["up"], true);
    let missing = migrate(dir, &["down", "--details"], false);
    assert!(missing.starts_with("cannot roll back 001_ticket.sql on desk.sqlite") && missing.contains("Add the reviewed rollback SQL"));
    assert!(!missing.contains("rolled back"));
    std::fs::write(&rollback, "DROP TABLE ticket;").unwrap();
    let dry = migrate(dir, &["down", "--dry-run", "--details"], true);
    assert!(dry.starts_with("would roll back 001_ticket.sql on desk.sqlite"), "{dry}");
    assert!(dry.contains("state_updated: false"));
    std::fs::write(&rollback, "DROP TABLE absent;").unwrap();
    let failed = migrate(dir, &["down", "--details"], false);
    assert!(failed.starts_with("could not finish the rollback") && failed.contains("corvid migrate status"));
    assert!(!failed.contains("rolled back"));
    std::fs::write(&rollback, "DROP TABLE ticket;").unwrap();
    let done = migrate(dir, &["down", "--details"], true);
    assert!(done.starts_with("rolled back 001_ticket.sql on desk.sqlite\ncorvid migrate down\n"), "{done}");
    assert!(done.contains("rollback: 001_ticket.sql") && done.contains("mutation_intent: rollback_latest"));
    let empty = migrate(dir, &["down", "--details"], true);
    assert!(empty.starts_with("nothing to roll back on desk.sqlite\n"), "{empty}");
    assert!(empty.contains("rollback: none") && empty.contains("mutation_intent: none"));
}

/// Without `--details`, `down` answers in one sentence, as `up` does,
/// whatever happened.
#[test]
fn rollback_says_one_sentence_unless_details_are_asked_for() {
    let dir = project();
    let dir = dir.path();
    let rollback = dir.join("migrations/down/001_ticket.sql.down.sql");
    assert_eq!(migrate(dir, &["up"], true).lines().count(), 1, "up says one line");
    let missing = migrate(dir, &["down"], false);
    assert_eq!(missing.lines().count(), 1, "{missing}");
    assert!(missing.starts_with("cannot roll back 001_ticket.sql on desk.sqlite"), "{missing}");
    std::fs::write(&rollback, "DROP TABLE ticket;").unwrap();
    let dry = migrate(dir, &["down", "--dry-run"], true);
    assert_eq!(dry, "would roll back 001_ticket.sql on desk.sqlite. A dry run changes nothing\n");
    let done = migrate(dir, &["down"], true);
    assert_eq!(done, "rolled back 001_ticket.sql on desk.sqlite\n");
    let empty = migrate(dir, &["down"], true);
    assert_eq!(empty, "nothing to roll back on desk.sqlite\n");
}
