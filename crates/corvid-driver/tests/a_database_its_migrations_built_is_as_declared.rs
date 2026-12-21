//! The start check's third question, whether each stored table is as
//! declared, never refuses a database its migrations built. A database
//! built by `corvid migrate up` runs the same files the second question
//! replays in memory, so wherever the replay matches the declarations, the
//! live database must too, under the same comparison. These tests hold
//! that for every example's kept migrations, written by the planner as it
//! stood in earlier releases, and for hand-written migrations in the forms
//! people write.

use corvid_runtime::tables::{migration_folders, register_sqlite_collations, scan_migration_files, stored_differences, unplanned_changes, LiveSqliteHistory, Rehearse, TableEngine, TableSchema};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the third question finds in a fresh SQLite database built by
/// running `folder`'s migrations in order: empty when it is as declared.
fn found_after_migrating(folder: &Path, schemas: &[TableSchema]) -> Vec<String> {
    found_after_migrating_and(folder, schemas, "")
}

/// [`found_after_migrating`], with `by_hand` run on the database after its
/// migrations, as a person would.
fn found_after_migrating_and(folder: &Path, schemas: &[TableSchema], by_hand: &str) -> Vec<String> {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    register_sqlite_collations(&connection).unwrap();
    for migration in scan_migration_files(folder).unwrap() {
        connection.execute_batch(&std::fs::read_to_string(&migration.path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", migration.path.display()));
    }
    connection.execute_batch(by_hand).unwrap();
    let mut live = LiveSqliteHistory(Arc::new(Mutex::new(connection)));
    let diff = stored_differences(schemas, &mut live, Rehearse::No).unwrap();
    let mut found: Vec<String> = diff.refusals.iter().map(|refusal| refusal.to_string()).collect();
    found.extend(diff.created.iter().map(|table| format!("create `{}`", table.name)));
    found.extend(diff.changed.iter().flat_map(|(table, change)| change.summary.iter().map(move |line| format!("`{}`: {line}", table.name))));
    found.extend(diff.recorded_tables.iter().map(|table| format!("records for `{}`", table.name)));
    found.extend(diff.index_changes);
    found
}

/// Whether the second question, the replay of `folder`'s migrations,
/// finds the declarations held.
fn replay_holds(folder: &Path, schemas: &[TableSchema]) -> bool {
    unplanned_changes(&scan_migration_files(folder).unwrap(), schemas).unwrap().is_none()
}

/// Every example project whose program declares SQLite tables and keeps
/// its migrations.
fn examples_with_migrations() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut found = Vec::new();
    let mut folders = vec![root];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.file_name().is_some_and(|name| name != "target" && name != "migrations") {
                folders.push(path);
            }
        }
        if folder.join("migrations").is_dir() && folder.join("src/main.cor").is_file() {
            found.push(folder);
        }
    }
    found.sort();
    found
}

#[test]
fn every_examples_kept_migrations_build_a_database_the_start_check_accepts() {
    let mut checked = Vec::new();
    for project in examples_with_migrations() {
        let program = project.join("src/main.cor");
        let source = std::fs::read_to_string(&program).unwrap();
        let Ok(schemas) = corvid_driver::table_schemas(&source, &program) else { continue };
        if schemas.is_empty() {
            continue;
        }
        let Ok(databases) = corvid_driver::declared_databases(&source, &program) else { continue };
        let names: Vec<&str> = databases.iter().map(|database| database.name.as_str()).collect();
        for (database, folder) in migration_folders(&project.join("migrations"), &names).unwrap() {
            let tables: Vec<TableSchema> = schemas.iter().filter(|table| table.database == database && table.engine == TableEngine::Sqlite).cloned().collect();
            if tables.is_empty() || !replay_holds(&folder, &tables) {
                continue;
            }
            assert_eq!(found_after_migrating(&folder, &tables), Vec::<String>::new(), "{}: database `{database}`", project.display());
            checked.push(format!("{}:{database}", project.display()));
        }
    }
    assert!(checked.len() >= 3, "the examples with SQLite tables and kept migrations: {checked:#?}");
}

/// Hand-written migrations in the forms people write: lowercase types,
/// `VARCHAR`, an `INT` key, a key without `NOT NULL`. Wherever the replay
/// holds the declaration, the live database does too.
#[test]
fn a_hand_written_migration_the_replay_accepts_builds_a_database_the_start_check_accepts() {
    let program = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int numbered
    subject: String
    note: Option<String>
    priority: Int

table Tag:
    key name: String
    weight: Int
"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, program).unwrap();
    let schemas = corvid_driver::table_schemas(program, &path).expect("program compiles");
    let forms = [
        "CREATE TABLE \"Ticket\" (\"id\" integer primary key, \"subject\" text not null, \"note\" text, \"priority\" integer not null, \"revision\" integer not null);\nCREATE TABLE \"Tag\" (\"name\" text primary key not null, \"weight\" integer not null, \"revision\" integer not null);",
        "CREATE TABLE \"Ticket\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"subject\" VARCHAR(80) NOT NULL, \"note\" VARCHAR(200), \"priority\" INT NOT NULL, \"revision\" INTEGER NOT NULL);\nCREATE TABLE \"Tag\" (\"name\" VARCHAR(40) PRIMARY KEY, \"weight\" INT NOT NULL, \"revision\" INT NOT NULL);",
        "CREATE TABLE \"Ticket\" (\"id\" INT PRIMARY KEY, \"subject\" TEXT NOT NULL, \"note\" TEXT, \"priority\" BIGINT NOT NULL, \"revision\" INTEGER NOT NULL);\nCREATE TABLE \"Tag\" (\"name\" TEXT NOT NULL PRIMARY KEY, \"weight\" INTEGER NOT NULL, \"revision\" INTEGER NOT NULL);",
    ];
    let mut accepted = 0;
    for form in forms {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("001_hand_written.sql"), form).unwrap();
        if replay_holds(folder.path(), &schemas) {
            accepted += 1;
            assert_eq!(found_after_migrating(folder.path(), &schemas), Vec::<String>::new(), "{form}");
        }
    }
    assert!(accepted >= 1, "at least one hand-written form is held by the replay");
}

/// An index dropped by hand from a database its migrations built is found,
/// and named.
#[test]
fn an_index_dropped_by_hand_is_found() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/project_board");
    let program = project.join("src/main.cor");
    let source = std::fs::read_to_string(&program).unwrap();
    let schemas = corvid_driver::table_schemas(&source, &program).expect("the example compiles");
    let folder = project.join("migrations");
    assert_eq!(found_after_migrating(&folder, &schemas), Vec::<String>::new());
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    register_sqlite_collations(&connection).unwrap();
    for migration in scan_migration_files(&folder).unwrap() {
        connection.execute_batch(&std::fs::read_to_string(&migration.path).unwrap()).unwrap();
    }
    let index: String = connection
        .query_row("SELECT name FROM sqlite_master WHERE type = 'index' AND sql IS NOT NULL ORDER BY name LIMIT 1", [], |row| row.get(0))
        .expect("the example's migrations make an index");
    let found = found_after_migrating_and(&folder, &schemas, &format!("DROP INDEX \"{index}\";"));
    assert!(!found.is_empty() && found.iter().any(|line| line.contains("index")), "the dropped index `{index}` is found: {found:#?}");
}
