//! The start check's third question, whether each stored table is as
//! declared, never refuses a database its migrations built. A database
//! built by `corvid migrate up` runs the same files the second question
//! replays in memory, so wherever the replay matches the declarations, the
//! live database must too, under the same comparison. These tests hold
//! that for every example's kept migrations, written by the planner as it
//! stood in earlier releases, and for hand-written migrations in the forms
//! people write. On PostgreSQL, when `CORVID_TEST_POSTGRES_URL` is set,
//! the reading list's hand-written PostgreSQL migrations are held the same
//! way, read through the catalog snapshot the start check reads.

use corvid_runtime::tables::postgres_catalog::CatalogSnapshot;
use corvid_runtime::tables::{migration_folders, Differences, PostgresTables, register_sqlite_collations, scan_migration_files, stored_differences, unplanned_changes, LiveSqliteHistory, Rehearse, TableEngine, TableSchema};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::{keep_extensions_apart, EXTENSIONS};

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
    described(stored_differences(schemas, &mut live, Rehearse::No).unwrap())
}

/// Each difference the comparison found, as a line.
fn described(diff: Differences<'_>) -> Vec<String> {
    let mut found: Vec<String> = diff.refusals.iter().map(|refusal| refusal.to_string()).collect();
    found.extend(diff.created.iter().map(|table| format!("create `{}`", table.name)));
    found.extend(diff.changed.iter().flat_map(|(table, change)| change.summary.iter().map(move |line| format!("`{}`: {line}", table.name))));
    found.extend(diff.recorded_tables.iter().map(|table| format!("records for `{}`", table.name)));
    found.extend(diff.index_changes.into_iter().map(|change| change.difference));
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
/// `VARCHAR`, `INT` and `BIGINT`, a key without `NOT NULL`. Each form is
/// held as it should be, by the replay and the live database alike.
#[test]
fn a_hand_written_migration_the_replay_accepts_builds_a_database_the_start_check_accepts() {
    let program = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int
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
    // Each form, and what both questions say of it: nothing, or the one
    // difference it has. SQLite reads `INT`, `BIGINT` and `VARCHAR` by
    // its own affinity rules; a key that is not exactly `INTEGER` is not
    // the rowid and can hold NULL unless it says `NOT NULL`.
    let forms: [(&str, Option<&str>); 5] = [
        (
            "CREATE TABLE \"Ticket\" (\"id\" integer primary key, \"subject\" text not null, \"note\" text, \"priority\" integer not null, \"revision\" integer not null);\nCREATE TABLE \"Tag\" (\"name\" text primary key not null, \"weight\" integer not null, \"revision\" integer not null);",
            None,
        ),
        (
            "CREATE TABLE \"Ticket\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"subject\" VARCHAR(80) NOT NULL, \"note\" VARCHAR(200), \"priority\" INT NOT NULL, \"revision\" INTEGER NOT NULL);\nCREATE TABLE \"Tag\" (\"name\" VARCHAR(40) PRIMARY KEY NOT NULL, \"weight\" INT NOT NULL, \"revision\" INT NOT NULL);",
            None,
        ),
        (
            "CREATE TABLE \"Ticket\" (\"id\" BIGINT PRIMARY KEY NOT NULL, \"subject\" TEXT NOT NULL, \"note\" TEXT, \"priority\" BIGINT NOT NULL, \"revision\" INTEGER NOT NULL);\nCREATE TABLE \"Tag\" (\"name\" TEXT NOT NULL PRIMARY KEY, \"weight\" INTEGER NOT NULL, \"revision\" INTEGER NOT NULL);",
            None,
        ),
        (
            "CREATE TABLE \"Ticket\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"subject\" TEXT NOT NULL, \"note\" TEXT, \"priority\" INTEGER NOT NULL, \"revision\" INTEGER NOT NULL);\nCREATE TABLE \"Tag\" (\"name\" VARCHAR(40) PRIMARY KEY, \"weight\" INT NOT NULL, \"revision\" INT NOT NULL);",
            Some("`Tag`: change `name` from an optional `String` to `String`"),
        ),
        (
            "CREATE TABLE \"Ticket\" (\"id\" INT PRIMARY KEY, \"subject\" TEXT NOT NULL, \"note\" TEXT, \"priority\" BIGINT NOT NULL, \"revision\" INTEGER NOT NULL);\nCREATE TABLE \"Tag\" (\"name\" TEXT NOT NULL PRIMARY KEY, \"weight\" INTEGER NOT NULL, \"revision\" INTEGER NOT NULL);",
            Some("`Ticket`: change `id` from an optional `Int` to `Int`"),
        ),
    ];
    for (form, difference) in forms {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("001_hand_written.sql"), form).unwrap();
        let found = found_after_migrating(folder.path(), &schemas);
        match difference {
            None => {
                assert!(replay_holds(folder.path(), &schemas), "the replay holds: {form}");
                assert_eq!(found, Vec::<String>::new(), "{form}");
            }
            Some(difference) => {
                assert!(!replay_holds(folder.path(), &schemas), "the replay finds it too: {form}");
                assert_eq!(found.len(), 1, "{form}: {found:#?}");
                assert!(found[0].starts_with(difference), "{form}: {found:#?}");
            }
        }
    }
}

/// A numbered key written by hand is held by whether it numbers its rows:
/// `AUTOINCREMENT`, in any case, is as declared; a plain `INTEGER PRIMARY
/// KEY` would give a deleted row's number again, so the replay and the
/// live database both find it, as the first `add` would.
#[test]
fn a_hand_written_numbered_key_is_held_by_whether_it_numbers_its_rows() {
    let program = "database desk:\n    engine: sqlite\n    location: \"desk.sqlite\"\n\ntable Ticket:\n    key id: Int numbered\n    subject: String\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, program).unwrap();
    let schemas = corvid_driver::table_schemas(program, &path).expect("program compiles");
    let numbered = "CREATE TABLE \"Ticket\" (\"id\" integer primary key autoincrement, \"subject\" text not null, \"revision\" integer not null);";
    let plain = "CREATE TABLE \"Ticket\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"subject\" TEXT NOT NULL, \"revision\" INTEGER NOT NULL);";
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("001_hand_written.sql"), numbered).unwrap();
    assert!(replay_holds(folder.path(), &schemas), "{numbered}");
    assert_eq!(found_after_migrating(folder.path(), &schemas), Vec::<String>::new(), "{numbered}");
    std::fs::write(folder.path().join("001_hand_written.sql"), plain).unwrap();
    assert!(!replay_holds(folder.path(), &schemas), "{plain}");
    let found = found_after_migrating(folder.path(), &schemas);
    assert!(found.len() == 1 && found[0].contains("key `id` is declared `numbered`, and the stored table does not number its rows"), "{found:#?}");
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

/// What the third question finds in a fresh PostgreSQL schema built by
/// running `folder`'s migrations in order and then `by_hand`, read through
/// the same snapshot the start check reads; `None` without a test
/// database.
fn found_on_postgres(folder: &Path, schemas: &[TableSchema], by_hand: &str) -> Option<Vec<String>> {
    found_on_postgres_as(folder, schemas, by_hand, Reader::Owner)
}

/// Who reads the schema.
#[derive(Clone, Copy, PartialEq)]
enum Reader {
    /// The role that made its tables.
    Owner,
    /// A role that may read the tables and nothing else, as a server that
    /// only shows data is given.
    MayOnlyRead,
}

fn found_on_postgres_as(folder: &Path, schemas: &[TableSchema], by_hand: &str, reader: Reader) -> Option<Vec<String>> {
    let Ok(base) = std::env::var("CORVID_TEST_POSTGRES_URL") else {
        eprintln!("skipping the PostgreSQL half: set CORVID_TEST_POSTGRES_URL");
        return None;
    };
    let schema = format!("corvid_as_declared_{}_{}", std::process::id(), NEXT_SCHEMA.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let separator = if base.contains('?') { '&' } else { '?' };
    // pgvector is kept in its own schema, which the test's path reaches
    // after its own, as every table test's does.
    let url = format!("{base}{separator}options=-csearch_path%3D{schema}%2C{EXTENSIONS}");
    let schemas: Vec<TableSchema> = schemas.iter().cloned().map(|table| TableSchema { engine: TableEngine::Postgres { tls: false, connections: 1 }, ..table }).collect();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    Some(runtime.block_on(async {
        let (admin, driver) = tokio_postgres::connect(&url, tokio_postgres::NoTls).await.expect("connect to the test database");
        tokio::spawn(driver);
        keep_extensions_apart(&admin).await;
        admin.batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}")).await.unwrap();
        for migration in scan_migration_files(folder).unwrap() {
            let sql = std::fs::read_to_string(&migration.path).unwrap();
            admin.batch_execute(&sql).await.unwrap_or_else(|e| panic!("{}: {e}", migration.path.display()));
        }
        admin.batch_execute(by_hand).await.unwrap();
        let role = format!("{schema}_reader");
        let url = match reader {
            Reader::Owner => url,
            Reader::MayOnlyRead => {
                let made = format!("DROP ROLE IF EXISTS {role}; CREATE ROLE {role}; GRANT USAGE ON SCHEMA {schema} TO {role}; GRANT SELECT ON ALL TABLES IN SCHEMA {schema} TO {role}");
                admin.batch_execute(&made).await.unwrap();
                format!("{url}%20-crole%3D{role}")
            }
        };
        let connection = PostgresTables::connect(&url, false).await.expect("connect to the test schema");
        let mut catalog = CatalogSnapshot::read(&connection, &schemas).await.expect("the catalog reads");
        let found = described(stored_differences(&schemas, &mut catalog, Rehearse::No).unwrap());
        admin.batch_execute(&format!("DROP SCHEMA {schema} CASCADE")).await.unwrap();
        if reader == Reader::MayOnlyRead {
            admin.batch_execute(&format!("DROP ROLE {role}")).await.unwrap();
        }
        found
    }))
}

static NEXT_SCHEMA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The reading list keeps hand-written PostgreSQL migrations beside its
/// SQLite ones. A database they build is accepted, and a column changed by
/// hand afterwards is found and named.
#[test]
fn the_reading_lists_postgres_migrations_build_a_database_the_start_check_accepts() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/reading_list");
    let folder = project.join("postgres/migrations");
    // The application, and the extraction it runs, whose queries ask for
    // their own indexes.
    let mut schemas = Vec::new();
    for program in ["src/main.cor", "src/extract.cor"] {
        let program = project.join(program);
        let source = std::fs::read_to_string(&program).unwrap();
        schemas = corvid_driver::table_schemas(&source, &program).expect("the example compiles");
        let Some(found) = found_on_postgres(&folder, &schemas, "") else { return };
        assert_eq!(found, Vec::<String>::new(), "{}", program.display());
    }
    let found = found_on_postgres(&folder, &schemas, "ALTER TABLE shelves ALTER COLUMN title DROP NOT NULL").unwrap();
    assert!(found.iter().any(|line| line.contains("`shelves`") && line.contains("`title`")), "the column changed by hand is found and named: {found:#?}");
}

/// A server whose role may only read the tables finds them as declared, and
/// still finds what is not. Every table seemed to it to have no key, so it
/// refused to start.
#[test]
fn a_role_that_may_only_read_finds_the_tables_as_declared() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/reading_list");
    let folder = project.join("postgres/migrations");
    let program = project.join("src/main.cor");
    let source = std::fs::read_to_string(&program).unwrap();
    let schemas = corvid_driver::table_schemas(&source, &program).expect("the example compiles");
    let Some(found) = found_on_postgres_as(&folder, &schemas, "", Reader::MayOnlyRead) else { return };
    assert_eq!(found, Vec::<String>::new());
    let by_hand = "ALTER TABLE shelves ALTER COLUMN title DROP NOT NULL";
    let found = found_on_postgres_as(&folder, &schemas, by_hand, Reader::MayOnlyRead).unwrap();
    assert!(found.iter().any(|line| line.contains("`shelves`") && line.contains("`title`")), "{found:#?}");
}

/// A column that a key's index only carries is no part of the key.
#[test]
fn a_column_a_keys_index_carries_is_not_a_key_column() {
    let program = "database desk:
    engine: sqlite
    location: \"desk.sqlite\"

table Ticket:
    key id: Int
    subject: String
";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, program).unwrap();
    let schemas = corvid_driver::table_schemas(program, &path).expect("program compiles");
    let folder = tempfile::tempdir().unwrap();
    let covering = "CREATE TABLE \"Ticket\" (\"id\" BIGINT NOT NULL, \"subject\" TEXT NOT NULL, \"revision\" BIGINT NOT NULL, PRIMARY KEY (\"id\") INCLUDE (\"subject\"));";
    std::fs::write(folder.path().join("001_hand_written.sql"), covering).unwrap();
    let Some(found) = found_on_postgres(folder.path(), &schemas, "") else { return };
    assert_eq!(found, Vec::<String>::new());
}

/// An index a person wrote under their own name serves the query it
/// fits, on both engines: a database holding it is accepted, and one whose
/// index is on another column is still found.
#[test]
fn a_hand_written_index_under_its_own_name_serves_its_query() {
    let program = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int
    owner: String
    subject: String

agent mine(owner: String) -> List<Ticket>:
    return Ticket.where(fn (t) -> t.owner == owner)
"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, program).unwrap();
    let schemas = corvid_driver::table_schemas(program, &path).expect("program compiles");
    assert!(schemas[0].indexes.iter().any(|index| index.columns == ["owner"]), "the query asks for an index on `owner`: {:#?}", schemas[0].indexes);
    // Each engine's own integer type, as a person writes it there.
    let migrations = |index_on: &str, integer: &str| {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join("001_hand_written.sql"),
            format!("CREATE TABLE \"Ticket\" (\"id\" {integer} PRIMARY KEY NOT NULL, \"owner\" TEXT NOT NULL, \"subject\" TEXT NOT NULL, \"revision\" {integer} NOT NULL);\nCREATE INDEX tickets_of_an_owner ON \"Ticket\" ({index_on});"),
        )
        .unwrap();
        folder
    };
    let (fits, misses) = (migrations("\"owner\"", "INTEGER"), migrations("\"subject\"", "INTEGER"));
    assert_eq!(found_after_migrating(fits.path(), &schemas), Vec::<String>::new(), "on SQLite");
    assert!(found_after_migrating(misses.path(), &schemas).iter().any(|line| line.contains("(owner)")), "on SQLite, an index on another column is found");
    let (fits, misses) = (migrations("\"owner\"", "BIGINT"), migrations("\"subject\"", "BIGINT"));
    if let Some(found) = found_on_postgres(fits.path(), &schemas, "") {
        assert_eq!(found, Vec::<String>::new(), "on PostgreSQL");
        let found = found_on_postgres(misses.path(), &schemas, "").unwrap();
        assert!(found.iter().any(|line| line.contains("(owner)")), "on PostgreSQL, an index on another column is found: {found:#?}");
    }
}

/// On PostgreSQL an index serves by what it is as well as by its columns:
/// a hand-written HNSW index with cosine distance serves `searched
/// approximately` under its own name, and one with another distance, or a
/// hash index for a lookup, is found as missing.
#[test]
fn on_postgres_an_index_serves_by_its_method_and_distance() {
    let program = r#"effect embedding_call:
    cost: $0.00002

model text_small:
    provider: openai
    name: "text-embedding-3-small"
    embeds: 2
    effects: embedding_call

database notes:
    engine: postgres
    location: env("CORVID_TEST_NOTES_URL")
    tls: disabled
    connections: 1

table Passage:
    key id: String
    topic: String
    meaning: Embedding<text_small> searched approximately

agent about(topic: String) -> List<Passage>:
    return Passage.where(fn (p) -> p.topic == topic)
"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, program).unwrap();
    let schemas = corvid_driver::table_schemas(program, &path).expect("program compiles");
    let table = &schemas[0];
    // The table and its record as the planner writes them; only the
    // indexes are a person's.
    let migrations = |indexes: &str| {
        let records = corvid_runtime::tables::plan_embedding_records(table, &[], &|_| None).expect("a new column is recorded");
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join("001_hand_written.sql"),
            format!(
                "{}\n{}\n{}\n{indexes}",
                corvid_runtime::tables::create_table_sql_on(table, table.engine),
                corvid_runtime::tables::create_record_table_sql(),
                records.join("\n"),
            ),
        )
        .unwrap();
        folder
    };
    let topic = "CREATE INDEX passages_of_a_topic ON \"Passage\" (\"topic\");";
    let fits = migrations(&format!("{topic}\nCREATE INDEX passages_by_meaning ON \"Passage\" USING hnsw (\"meaning\" vector_cosine_ops);"));
    let Some(found) = found_on_postgres(fits.path(), &schemas, "") else { return };
    assert_eq!(found, Vec::<String>::new(), "HNSW with cosine distance under its own name");

    let l2 = migrations(&format!("{topic}\nCREATE INDEX passages_by_meaning ON \"Passage\" USING hnsw (\"meaning\" vector_l2_ops);"));
    let found = found_on_postgres(l2.path(), &schemas, "").unwrap();
    assert!(found.iter().any(|line| line.contains("no approximate index on (meaning)")), "another distance is found: {found:#?}");

    let hash = migrations("CREATE INDEX passages_of_a_topic ON \"Passage\" USING hash (\"topic\");\nCREATE INDEX passages_by_meaning ON \"Passage\" USING hnsw (\"meaning\" vector_cosine_ops);");
    let found = found_on_postgres(hash.path(), &schemas, "").unwrap();
    assert!(found.iter().any(|line| line.contains("no index on (topic)")), "a hash index answers no range or order: {found:#?}");
}
