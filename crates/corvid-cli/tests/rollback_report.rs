//! The first line tells a person what happened. The fields below are
//! still available to scripts.
use std::process::Command;

#[test]
fn rollback_reports_the_result_before_its_fields() {
    let dir = tempfile::tempdir().unwrap();
    let migrations = dir.path().join("migrations");
    std::fs::create_dir_all(migrations.join("down")).unwrap();
    std::fs::write(
        migrations.join("001_ticket.sql"),
        "CREATE TABLE ticket(id INTEGER);",
    )
    .unwrap();
    let run = |action: &str, dry: bool, success: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_corvid"));
        cmd.current_dir(dir.path())
            .args(["migrate", action, "--database", "desk.sqlite"]);
        if dry {
            cmd.arg("--dry-run");
        }
        let out = cmd.output().unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    run("up", false, true);
    let missing = run("down", false, false);
    assert!(
        missing.starts_with("cannot roll back 001_ticket.sql on desk.sqlite")
            && missing.contains("Add the reviewed rollback SQL")
    );
    assert!(!missing.contains("rolled back"));
    let rollback = migrations.join("down/001_ticket.sql.down.sql");
    std::fs::write(&rollback, "DROP TABLE ticket;").unwrap();
    let dry = run("down", true, true);
    assert!(
        dry.starts_with("would roll back 001_ticket.sql on desk.sqlite"),
        "{dry}"
    );
    assert!(dry.contains("state_updated: false"));
    std::fs::write(&rollback, "DROP TABLE absent;").unwrap();
    let failed = run("down", false, false);
    assert!(
        failed.starts_with("could not finish the rollback")
            && failed.contains("corvid migrate status")
    );
    assert!(!failed.contains("rolled back"));
    std::fs::write(&rollback, "DROP TABLE ticket;").unwrap();
    let done = run("down", false, true);
    assert!(
        done.starts_with("rolled back 001_ticket.sql on desk.sqlite\ncorvid migrate down\n"),
        "{done}"
    );
    assert!(
        done.contains("rollback: 001_ticket.sql")
            && done.contains("mutation_intent: rollback_latest")
    );
    let empty = run("down", false, true);
    assert!(
        empty.starts_with("nothing to roll back on desk.sqlite\n"),
        "{empty}"
    );
    assert!(empty.contains("rollback: none") && empty.contains("mutation_intent: none"));
}
