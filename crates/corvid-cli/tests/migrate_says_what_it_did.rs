//! `corvid migrate status` and `up` say what they found or did in a first
//! line a person can read, and the fields after it describe the database
//! as the command left it. `up` used to print the fields before applying,
//! so a migration it had just applied was reported as `status:pending`
//! with `applied_count: 0`.

use std::path::Path;
use std::process::Command;

fn migrate(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("migrate")
        .args(args)
        .args(["--dir", "migrations", "--state", "state.json", "--database", "desk.sqlite"])
        .current_dir(dir)
        .output()
        .unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn first_line(said: &str) -> &str {
    said.lines().next().unwrap_or_default()
}

#[test]
fn up_says_what_it_applied_and_reports_the_state_it_left() {
    let dir = tempfile::tempdir().unwrap();
    let migrations = dir.path().join("migrations");
    std::fs::create_dir(&migrations).unwrap();

    // No migration files yet.
    let (ok, said) = migrate(dir.path(), &["up"]);
    assert!(ok, "{said}");
    assert_eq!(first_line(&said), "nothing to apply: `migrations` holds no migrations; `corvid migrate plan` writes one from the program's tables");

    std::fs::write(migrations.join("001_create_ticket.sql"), "CREATE TABLE ticket (id TEXT PRIMARY KEY);\n").unwrap();

    let (ok, said) = migrate(dir.path(), &["status"]);
    assert!(ok, "{said}");
    assert_eq!(first_line(&said), "1 migration still to apply to desk.sqlite: 001_create_ticket.sql; run `corvid migrate up`");
    assert!(said.contains("pending_count: 1") && said.contains("status:pending"), "{said}");

    let (ok, said) = migrate(dir.path(), &["up", "--dry-run"]);
    assert!(ok, "{said}");
    assert_eq!(first_line(&said), "would apply 1 migration to desk.sqlite: 001_create_ticket.sql; a dry run changes nothing");
    assert!(said.contains("pending_count: 1") && said.contains("state_updated: false") && said.contains("mutation_intent: none"), "{said}");

    // Applying says so first, and the fields are the state it left.
    let (ok, said) = migrate(dir.path(), &["up"]);
    assert!(ok, "{said}");
    assert_eq!(first_line(&said), "applied 1 migration to desk.sqlite: 001_create_ticket.sql");
    assert!(said.contains("applied_count: 1") && said.contains("pending_count: 0"), "{said}");
    assert!(said.contains("status:applied") && !said.contains("status:pending"), "{said}");
    assert!(said.contains("state_updated: true") && said.contains("mutation_intent: apply_pending"), "{said}");

    // A second migration is applied with the first already in place.
    std::fs::write(migrations.join("002_create_note.sql"), "CREATE TABLE note (id TEXT PRIMARY KEY);\n").unwrap();
    std::fs::write(migrations.join("003_create_reply.sql"), "CREATE TABLE reply (id TEXT PRIMARY KEY);\n").unwrap();
    let (ok, said) = migrate(dir.path(), &["up"]);
    assert!(ok, "{said}");
    assert_eq!(first_line(&said), "applied 2 migrations to desk.sqlite: 002_create_note.sql, 003_create_reply.sql");
    assert!(said.contains("applied_count: 3") && said.contains("pending_count: 0"), "{said}");

    for action in ["up", "status"] {
        let (ok, said) = migrate(dir.path(), &[action]);
        assert!(ok, "{said}");
        assert_eq!(first_line(&said), "desk.sqlite is up to date: 3 migrations applied, none pending", "{action}");
    }

    // A migration changed after it was applied stops the command.
    std::fs::write(migrations.join("002_create_note.sql"), "CREATE TABLE note (id TEXT PRIMARY KEY, text TEXT);\n").unwrap();
    let (ok, said) = migrate(dir.path(), &["up"]);
    assert!(!ok, "{said}");
    assert_eq!(first_line(&said), "stopped: the migration files in `migrations` and the history of desk.sqlite disagree; nothing was changed");
    assert!(said.contains("drift_found: 1") && said.contains("state_updated: false"), "{said}");
}
