//! A test database on each engine the table tests run on (B09 P4).
//!
//! SQLite always runs, in a temporary file. Postgres runs when
//! `CORVID_TEST_POSTGRES_URL` names a test database; each test gets its
//! own schema there, so tests never see each other's rows, and the
//! schema is dropped at the end. A test's search path is its own schema
//! and `corvid_extensions`, where pgvector is kept, and never `public`:
//! a table another test or tool leaves in `public` cannot stand in for a
//! table this test has not created. Without the variable the Postgres half
//! prints `skipping:` and the test still checks SQLite.
//!
//! Tables are created from the program's own declarations through the
//! runtime's `CREATE TABLE`, the statement `corvid migrate plan` writes,
//! so a test cannot drift from what a migration would create.

#![allow(dead_code)]

use corvid_runtime::tables::{create_table_sql_on, TableEngine};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// The schema pgvector is kept in on the test database.
pub const EXTENSIONS: &str = "corvid_extensions";

/// Keep pgvector in its own schema, installed or moved there once, under
/// a transaction's advisory lock because many test processes start at
/// once; the lock goes with the transaction, even when it fails.
/// Installed from a test's own schema instead, it would go when that
/// schema is dropped; left in `public`, every test would search `public`
/// too. Once pgvector is there, the usual case, nothing is locked.
///
/// Moving it can still collide with another process using the type at
/// that moment (a deadlock, or a migration's own `CREATE EXTENSION`), so a
/// failed attempt is rolled back and tried again, and the last failure is
/// shown with the database's own words.
pub async fn keep_extensions_apart(client: &tokio_postgres::Client) {
    let in_place = format!("SELECT 1 FROM pg_extension WHERE extname = 'vector' AND extnamespace::regnamespace::text = '{EXTENSIONS}'");
    let setup = format!(
        "BEGIN; SELECT pg_advisory_xact_lock(7303); \
         CREATE SCHEMA IF NOT EXISTS {EXTENSIONS}; \
         DO $$ BEGIN \
           IF NOT EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'vector') THEN \
             CREATE EXTENSION vector SCHEMA {EXTENSIONS}; \
           ELSIF (SELECT extnamespace::regnamespace::text FROM pg_extension WHERE extname = 'vector') <> '{EXTENSIONS}' THEN \
             ALTER EXTENSION vector SET SCHEMA {EXTENSIONS}; \
           END IF; \
         END $$; \
         COMMIT;"
    );
    let mut last = String::new();
    for attempt in 0..6u64 {
        if client.query_opt(&in_place, &[]).await.is_ok_and(|row| row.is_some()) {
            return;
        }
        match client.batch_execute(&setup).await {
            Ok(()) => return,
            Err(error) => {
                last = error.as_db_error().map_or_else(|| error.to_string(), |db| format!("{} ({})", db.message(), db.code().code()));
                let _ = client.batch_execute("ROLLBACK").await;
                tokio::time::sleep(std::time::Duration::from_millis(100 * (attempt + 1))).await;
            }
        }
    }
    panic!("keep pgvector in its own schema on the test database: {last}");
}

pub enum TestDatabase {
    Sqlite { _dir: tempfile::TempDir, path: std::path::PathBuf },
    Postgres { client: tokio_postgres::Client, schema: String, env: String },
}

impl TestDatabase {
    /// A database on every engine available here.
    pub async fn every_engine() -> Vec<TestDatabase> {
        let mut databases = vec![Self::sqlite()];
        match std::env::var("CORVID_TEST_POSTGRES_URL") {
            Ok(url) => databases.push(Self::postgres(&url).await),
            Err(_) => eprintln!("skipping: set CORVID_TEST_POSTGRES_URL to run the table tests on Postgres too"),
        }
        databases
    }

    pub fn sqlite() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("library.sqlite");
        TestDatabase::Sqlite { _dir: dir, path }
    }

    async fn postgres(url: &str) -> Self {
        let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls)
            .await
            .unwrap_or_else(|e| panic!("CORVID_TEST_POSTGRES_URL does not connect: {e}"));
        tokio::spawn(connection);
        keep_extensions_apart(&client).await;
        // The process, a counter and the clock: unique across runs, even
        // when a killed run left its schema behind under a reused process id.
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let schema = format!("corvid_test_{}_{}_{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        // The program reaches the schema through `search_path`, so the
        // tables this connection creates must land there too.
        client
            .batch_execute(&format!("CREATE SCHEMA {schema}; SET search_path TO {schema}, {EXTENSIONS}"))
            .await
            .expect("create the test schema");
        let separator = if url.contains('?') { '&' } else { '?' };
        let env = format!("CORVID_TEST_DATABASE_{}", schema.to_uppercase());
        std::env::set_var(&env, format!("{url}{separator}options=-csearch_path%3D{schema}%2C{EXTENSIONS}"));
        TestDatabase::Postgres { client, schema, env }
    }

    pub fn engine(&self) -> TableEngine {
        match self {
            TestDatabase::Sqlite { .. } => TableEngine::Sqlite,
            TestDatabase::Postgres { .. } => TableEngine::Postgres { tls: false, connections: 4 },
        }
    }

    /// The settings a program's `database` block declares for this
    /// database, without `tables:`.
    pub fn settings(&self) -> String {
        match self {
            TestDatabase::Sqlite { path, .. } => {
                format!("    engine: sqlite\n    location: \"{}\"", path.to_string_lossy().replace('\\', "/"))
            }
            TestDatabase::Postgres { env, .. } => {
                format!("    engine: postgres\n    location: env(\"{env}\")\n    tls: disabled\n    connections: 4")
            }
        }
    }

    /// Create the tables `source` declares, with the indexes a migration
    /// would give them, `unique` rules included.
    pub async fn create_tables(&self, source: &str) {
        self.create_tables_at(source, std::path::Path::new("program.cor")).await;
    }

    /// [`Self::create_tables`] for a program at `path`, whose imports, such
    /// as a model folder, resolve beside it.
    pub async fn create_tables_at(&self, source: &str, path: &std::path::Path) {
        let sql = self.creation_sql(source, path);
        match self {
            TestDatabase::Sqlite { path, .. } => {
                let connection = rusqlite::Connection::open(path).expect("open");
                corvid_runtime::tables::register_sqlite_collations(&connection).expect("register collations");
                connection.execute_batch(&sql).expect("create tables");
            }
            TestDatabase::Postgres { client, .. } => client.batch_execute(&sql).await.expect("create tables"),
        }
    }

    /// [`Self::create_tables`], also writing what it ran to
    /// `dir/migrations/` as one migration, as `corvid migrate` leaves a
    /// migrated database: a program started in `dir` finds its tables
    /// both in the database and in their migrations.
    #[allow(dead_code)]
    pub async fn migrate_tables_in(&self, source: &str, dir: &std::path::Path) {
        self.write_migration_in(source, dir);
        self.create_tables(source).await;
    }

    /// Write the migration that creates the tables of `source` to
    /// `dir/migrations/`, without running it: for a database whose tables
    /// [`Self::create_tables`] already made, so a program started in `dir`
    /// finds them in their migrations too.
    #[allow(dead_code)]
    pub fn write_migration_in(&self, source: &str, dir: &std::path::Path) {
        let sql = self.creation_sql(source, std::path::Path::new("program.cor"));
        write_migration(dir, &sql);
    }

    /// [`Self::write_migration_in`] for a program at `path`, whose imports,
    /// such as a model folder, resolve beside it: the migration is written
    /// to `migrations/` in `path`'s folder.
    #[allow(dead_code)]
    pub fn write_migration_beside(&self, source: &str, path: &std::path::Path) {
        let sql = self.creation_sql(source, path);
        write_migration(path.parent().expect("the program's folder"), &sql);
    }

    /// The SQL that creates the tables of `source`, their indexes and its
    /// embedding models' records.
    fn creation_sql(&self, source: &str, path: &std::path::Path) -> String {
        let schemas = corvid_driver::table_schemas(source, path).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
        let mut sql = schemas.iter().map(|table| create_table_sql_on(table, self.engine())).collect::<Vec<_>>().join("\n");
        for table in &schemas {
            for corvid_runtime::tables::IndexChange { statement, .. } in corvid_runtime::tables::plan_index_changes(table, &[]) {
                sql.push_str(&statement);
                sql.push('\n');
            }
        }
        // Each embedding column's model, recorded as a planned migration
        // records it (embedding models MI-1, MI-2).
        if schemas.iter().any(|table| !table.embedding_models.is_empty()) {
            sql.push_str(&corvid_runtime::tables::create_record_table_sql());
            sql.push('\n');
            for table in &schemas {
                let records = corvid_runtime::tables::plan_embedding_records(table, &[], &|_| None).expect("a new table's records");
                for statement in records {
                    sql.push_str(&statement);
                    sql.push('\n');
                }
            }
        }
        sql
    }

    /// Run `sql` on the database as plain SQL, past the program's rules, as
    /// another tool or an older release could have written it.
    pub async fn execute(&self, sql: &str) {
        match self {
            TestDatabase::Sqlite { path, .. } => {
                rusqlite::Connection::open(path).expect("open").execute_batch(sql).expect("plain SQL runs");
            }
            TestDatabase::Postgres { client, .. } => client.batch_execute(sql).await.expect("plain SQL runs"),
        }
    }

    /// Remove the database, so a replay is shown not to need it.
    pub async fn remove(&self) {
        match self {
            TestDatabase::Sqlite { path, .. } => std::fs::remove_file(path).expect("remove the database"),
            TestDatabase::Postgres { client, schema, .. } => {
                client.batch_execute(&format!("DROP SCHEMA {schema} CASCADE")).await.expect("drop the test schema");
            }
        }
    }

    /// Whether the removed database is still gone.
    pub async fn is_gone(&self) -> bool {
        match self {
            TestDatabase::Sqlite { path, .. } => !path.exists(),
            TestDatabase::Postgres { client, schema, .. } => client
                .query_opt("SELECT 1 FROM pg_namespace WHERE nspname = $1", &[schema])
                .await
                .expect("look up the schema")
                .is_none(),
        }
    }

    /// Drop a Postgres test schema; a SQLite file goes with its directory.
    pub async fn finish(self) {
        if let TestDatabase::Postgres { client, schema, .. } = &self {
            client.batch_execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE")).await.expect("drop the test schema");
        }
    }

    pub fn label(&self) -> &'static str {
        self.engine().name()
    }
}

/// Write `sql` to `dir/migrations/` as its one migration.
fn write_migration(dir: &std::path::Path, sql: &str) {
    std::fs::create_dir_all(dir.join("migrations")).expect("migrations folder");
    std::fs::write(dir.join("migrations").join("0001_tables.sql"), sql).expect("write the migration");
}
