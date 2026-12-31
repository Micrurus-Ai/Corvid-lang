//! What has been applied to a database is read from the database. The
//! state file beside it is a copy, and outlives a database deleted to
//! start over. `corvid migrate up` used to trust the file: against the
//! new, empty database it reported every migration as applied and did
//! nothing, and `corvid serve` then refused to start for the missing
//! table and named `corvid migrate up` as the fix.

use std::path::Path;
use std::process::Command;

fn migrate(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("migrate")
        .args(args)
        .args(["--dir", "migrations", "--state", "state.json", "--database", "desk.sqlite"])
        .current_dir(dir)
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn first_line(said: &str) -> &str {
    said.lines().next().unwrap_or_default()
}

fn tables(database: &Path) -> Vec<String> {
    let connection = rusqlite::Connection::open(database).unwrap();
    let mut statement = connection.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name").unwrap();
    let names = statement.query_map([], |row| row.get::<_, String>(0)).unwrap();
    // The program's own tables: not the migration history's.
    names.map(Result::unwrap).filter(|name| !name.starts_with('_')).collect()
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("migrations")).unwrap();
    std::fs::write(dir.path().join("migrations/001_create_ticket.sql"), "CREATE TABLE ticket (id TEXT PRIMARY KEY);
").unwrap();
    dir
}

#[test]
fn a_deleted_database_is_migrated_again_from_the_start() {
    let dir = project();
    let database = dir.path().join("desk.sqlite");
    let (ok, said, _) = migrate(dir.path(), &["up"]);
    assert!(ok && first_line(&said) == "applied 1 migration to desk.sqlite: 001_create_ticket.sql", "{said}");
    assert_eq!(tables(&database), ["ticket"]);
    assert!(dir.path().join("state.json").exists());

    // Start over: the database goes, the state file stays.
    std::fs::remove_file(&database).unwrap();

    // Nothing is applied to a database that does not exist.
    let (ok, said, noted) = migrate(dir.path(), &["status"]);
    assert!(ok, "{said}");
    assert_eq!(first_line(&said), "1 migration still to apply to desk.sqlite: 001_create_ticket.sql; run `corvid migrate up`");
    assert!(noted.starts_with("note: this database is empty, so it starts from the first migration; ") && noted.contains("state.json` lists 1 migration as applied to an earlier database, and is not used"), "{noted}");

    // And `up` applies it again: the table is back.
    let (ok, said, _) = migrate(dir.path(), &["up"]);
    assert!(ok && first_line(&said) == "applied 1 migration to desk.sqlite: 001_create_ticket.sql", "{said}");
    assert_eq!(tables(&database), ["ticket"]);

    // The database now holds its history, and no note is needed.
    let (ok, said, noted) = migrate(dir.path(), &["up"]);
    assert!(ok && first_line(&said) == "desk.sqlite is up to date: 1 migration applied, none pending", "{said}");
    assert!(noted.is_empty(), "{noted}");
}

/// The same for a database file that exists and is empty, which is what
/// a server leaves behind when it opens a database that was deleted.
#[test]
fn an_empty_database_file_is_migrated_from_the_start() {
    let dir = project();
    let database = dir.path().join("desk.sqlite");
    let (ok, said, _) = migrate(dir.path(), &["up"]);
    assert!(ok, "{said}");
    std::fs::remove_file(&database).unwrap();
    drop(rusqlite::Connection::open(&database).unwrap());
    assert!(tables(&database).is_empty());

    let (ok, said, _) = migrate(dir.path(), &["up"]);
    assert!(ok && first_line(&said) == "applied 1 migration to desk.sqlite: 001_create_ticket.sql", "{said}");
    assert_eq!(tables(&database), ["ticket"]);
}
