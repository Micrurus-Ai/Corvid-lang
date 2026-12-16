//! A test has a database of its own
//! (`docs/proposals/a-test-has-a-database-of-its-own.md`).
//!
//! `corvid test` ran a test's table operations against the database the
//! application uses, so a test that added a row added it to a person's
//! data. Under a test run every table operation is sent here for its
//! database's location: a file made for the one test, holding the
//! program's declared tables with no rows, and removed afterwards. The
//! application's database is never opened.
//!
//! The file is made from the declarations, by the statements `corvid
//! migrate plan` writes for an empty database, so a test needs no planned
//! migration and runs against what the source says. A table on Postgres is
//! refused: no file behaves as Postgres does, and falling back to the
//! application's database would be the fault this removes.

use super::{create_record_table_sql, create_table_sql, plan_embedding_records, plan_index_changes, TableEngine, TableSchema};
use crate::errors::RuntimeError;
use crate::Runtime;
use corvid_ast::DatabaseLocation;
use std::collections::HashMap;
use std::path::PathBuf;

/// The databases of the test that is running.
pub(super) struct TestDatabases {
    schemas: Vec<TableSchema>,
    /// The directory this test's files are in, made when the first is.
    dir: Option<PathBuf>,
    /// Each database the test has reached, by name, and its file.
    made: HashMap<String, String>,
}

impl TestDatabases {
    fn new(schemas: Vec<TableSchema>) -> Self {
        Self { schemas, dir: None, made: HashMap::new() }
    }

    /// The file holding `database` for this test, made empty on first use.
    fn file_of(&mut self, database: &str) -> Result<String, RuntimeError> {
        if let Some(path) = self.made.get(database) {
            return Ok(path.clone());
        }
        let failed = |what: &str, why: String| RuntimeError::Other(format!("cannot {what} the test's own database `{database}`: {why}"));
        let dir = match &self.dir {
            Some(dir) => dir.clone(),
            None => {
                let name = crate::held_upload::random_name().map_err(|why| failed("name", why))?;
                let dir = std::env::temp_dir().join(format!("corvid-test-{name}"));
                std::fs::create_dir_all(&dir).map_err(|e| failed("make a directory for", e.to_string()))?;
                self.dir = Some(dir.clone());
                dir
            }
        };
        // Named by a number: a database's own name never reaches a path.
        let path = dir.join(format!("{}.sqlite", self.made.len())).to_string_lossy().into_owned();
        let connection = rusqlite::Connection::open(&path).map_err(|e| failed("create", e.to_string()))?;
        super::register_sqlite_collations(&connection).map_err(|e| failed("prepare", e.to_string()))?;
        for statement in statements_for_an_empty_database(&self.schemas, database).map_err(|why| failed("lay out", why))? {
            connection.execute_batch(&statement).map_err(|e| failed("lay out", format!("{e}, running `{statement}`")))?;
        }
        self.made.insert(database.to_string(), path.clone());
        Ok(path)
    }
}

impl Drop for TestDatabases {
    fn drop(&mut self) {
        if let Some(dir) = self.dir.take() {
            // Best effort: a file still open on Windows stays until the
            // system clears its temporary directory.
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The statements that create `database`'s declared tables in an empty
/// SQLite database: each table, the record of each embedding column's
/// model, and the indexes its queries need. These are the pieces `corvid
/// migrate plan` writes into a first migration.
pub fn statements_for_an_empty_database(schemas: &[TableSchema], database: &str) -> Result<Vec<String>, String> {
    let mut statements = Vec::new();
    let tables: Vec<&TableSchema> = schemas.iter().filter(|schema| schema.database == database).collect();
    for table in &tables {
        statements.push(create_table_sql(table));
    }
    for table in &tables {
        if table.embedding_models.is_empty() {
            continue;
        }
        statements.push(create_record_table_sql());
        statements.extend(plan_embedding_records(table, &[], &|_| None).map_err(|refusals| refusals.join("; "))?);
    }
    for table in &tables {
        statements.extend(plan_index_changes(table, &[]).into_iter().map(|(_, statement)| statement));
    }
    Ok(statements)
}

impl Runtime {
    /// From here on, table operations run against a database made for the
    /// test that is running, laid out from `schemas`, and never against
    /// the application's. `corvid test` calls this once, before any test.
    pub fn give_tests_their_own_databases(&self, schemas: Vec<TableSchema>) {
        *self.table_databases.tests.lock().unwrap_or_else(|e| e.into_inner()) = Some(TestDatabases::new(schemas));
        self.table_databases.forget_connections();
    }

    /// Start a test: the databases of the test before are dropped, and
    /// the next table operation finds its tables with no rows. Does
    /// nothing outside a test run.
    pub fn start_a_test_with_empty_databases(&self) {
        let mut tests = self.table_databases.tests.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(current) = tests.take() {
            self.table_databases.forget_connections();
            let schemas = current.schemas.clone();
            drop(current);
            *tests = Some(TestDatabases::new(schemas));
        }
    }

    /// Where `database` is, for a table operation: the declared location,
    /// or under a test run the test's own file.
    pub(super) fn located(&self, database: &str, location: &DatabaseLocation, engine: TableEngine) -> Result<String, RuntimeError> {
        let mut tests = self.table_databases.tests.lock().unwrap_or_else(|e| e.into_inner());
        let Some(tests) = tests.as_mut() else {
            return super::resolve_location(location);
        };
        match engine {
            TableEngine::Sqlite => tests.file_of(database),
            TableEngine::Postgres { .. } => Err(RuntimeError::Other(format!(
                "a test reached the Postgres database `{database}`. A test does not run against the application's database, and a test database for Postgres is not built yet. Test the parts that do not reach its tables, or keep the tested program's tables in an `engine: sqlite` database"
            ))),
        }
    }
}
