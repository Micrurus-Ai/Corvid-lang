//! Table storage (B09): the SQL behind `Shelf.get`, `Shelf.insert`,
//! `Shelf.save` and `Shelf.delete`; queries live in [`query`].
//!
//! On SQLite, operations run through the same
//! [`crate::db::DbHandleRegistry`] the `std.db` tools use, so they share
//! its per-file writer lock and parameter-only binding. On Postgres they
//! run on an asynchronous connection per location ([`postgres`]). Either
//! way values never become SQL text, and [`dialect`] spells each
//! statement for its engine. Rows travel as [`DbValue`]s in column
//! order, with `revision` last; the interpreter converts its own values
//! to and from them.
//!
//! Every write is a compare-and-set on `revision`: `save` and `delete`
//! succeed only when the stored row still has the revision the caller
//! read, and each successful write advances it.

use crate::db::{DbHandleInner, DbValue};
use crate::errors::RuntimeError;
use crate::Runtime;
use corvid_ast::DatabaseLocation;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod conflict;
mod database_file;
pub use database_file::for_a_shell;
pub(crate) use database_file::DatabaseFile;
mod declared;
mod declared_query;
mod declared_aggregate;
mod dialect;
mod embedding_record;
mod live;
mod live_watch;
pub mod live_wire;
pub use live_watch::{watched_tables, Watched, WrittenBatch};
mod test_databases;
mod live_order;
mod live_recheck;
pub use live_recheck::written_keys_filter;
pub mod exact_columns;
mod indexes;
mod job_record;
pub use job_record::{create_job_record_table_sql, JOB_RECORD_TABLE};
pub(crate) use job_record::{JobTableRecords, WriteTarget};
mod migration;
mod migration_history;
pub use migration_history::{compare, migration_folders, replay, scan_migration_files, stored_differences, Rehearse, unplanned_after_applying, unplanned_at_start, unplanned_changes, unplanned_sqlite, DeclaredSchemas, LiveSqliteHistory, Differences, UnplannedChanges, MigrationFile, MigrationHistory, SqliteHistory};
mod pool;
mod presence;
mod postgres;
pub mod postgres_catalog;
mod nearest;
mod query;
mod recorded;
mod row_bridge;
mod row_json;
mod schema;
mod sealed;
mod shared_commits;
mod stored_as_declared;
pub use stored_as_declared::hand_edit_refusal;
pub(crate) mod timing;
mod transaction;
mod undo;
pub(crate) use shared_commits::new_instance_id;
pub use shared_commits::{listener_name, LISTENER_NAME};
pub use conflict::WriteConflict;
pub use declared::{column_kinds, DeclaredDatabase, DeclaredTable};
pub use declared_aggregate::{AggregateAnswer, AggregateFailure, DeclaredAggregate};
pub use declared_query::{compared_value, refuse_too_many_values, DeclaredFilter, DeclaredQuery, QueryOperands};
pub use row_json::{column_from_json, json_from_column, json_from_row, key_columns, row_from_json, stored_row_breaks_its_rule};
pub use live::{apply_live_changes, live_changes, live_key_of, live_key_text, report_commits_with, LiveChange, LiveChangeKind, LiveMessage, LiveRow, TableCommit, WrittenRows};
pub use live_order::{merge_rechecked, OrderColumn, RowOrder, MOST_ROWS_RECHECKED};
pub use dialect::TableEngine;
pub use sealed::{open_sealed, seal_secret, sealed_context};
pub(crate) use sealed::DECODED_KEY_MARKER;
pub(crate) use row_json::{bridged_json_from_row, bridged_row_from_json};
pub(crate) use row_bridge::RowBridge;
pub use indexes::{
    approximate_index, approximate_prefix, derive_indexes, managed_prefix, plan_index_changes, unique_prefix, IndexChange, QueryShape, StoredIndex, TableIndex,
    APPROXIMATE_METHOD, APPROXIMATE_OPERATOR_CLASS, ORDERED_METHOD,
};
pub use exact_columns::{parse_zoned_time_column_text, register_sqlite_collations, zoned_time_column_text};
pub use transaction::TableTransaction;
pub use undo::{undo_changes, UndoOutcome};
pub use test_databases::statements_for_an_empty_database;
pub use embedding_record::{create_record_table_sql, plan_embedding_records, RECORD_TABLE as EMBEDDING_RECORD_TABLE};
pub use migration::{plan_table_change, PlanRefusal, StoredColumn, TableChange};
pub use query::{aggregate_sql, query_sql, refuse_negative_take, InnerQuery, NearestOrder, TableAggregate, TableFilter, TableQuery, MOST_LIST_VALUES};
pub use nearest::{cosine_similarity, rank_nearest};
pub use schema::{column_kind, create_table_sql, create_table_sql_on, is_sealed_column, untainted, ColumnKind, TableColumn, TableSchema};
pub use postgres::{connect_failure, connection_config, PostgresTables, VerifiedTls};
pub use presence::TablePresence;
use recorded::{call_name, json_row, row_json, value_json};
use schema::{create_table_named, quote};

/// One table as an operation sees it.
#[derive(Debug, Clone, Copy)]
pub struct TableRef<'a> {
    pub name: &'a str,
    /// The name of the database it lives in, which a commit announces.
    pub database: &'a str,
    /// The key's columns, in declaration order: one, or several that
    /// identify a row together.
    pub keys: &'a [String],
    /// Column names in declaration order, with `revision` last.
    pub columns: &'a [String],
    /// How each column is stored, in [`Self::columns`] order.
    pub kinds: &'a [ColumnKind],
    /// Each `unique` rule's columns (B09 P10).
    pub unique: &'a [Vec<String>],
    pub location: &'a DatabaseLocation,
    pub engine: TableEngine,
    /// The `atomic:` block this operation runs inside, if any.
    pub transaction: Option<&'a TableTransaction>,
    /// For a write, the row's key as live subscriptions identify it
    /// ([`LiveRow::key`]: the key fields' public JSON as compact array
    /// text), so the commit can name the row and the revision it
    /// reached. The interpreter computes it with the encoder the live
    /// snapshot uses; `None` leaves the row out of the commit's detail.
    pub row_key: Option<&'a str>,
}

/// A row's values, in [`TableRef::columns`] order.
pub type Row = Vec<DbValue>;

/// The open connection for each database, shared by a runtime's table
/// operations.
#[derive(Default, Clone)]
pub struct TableDatabases {
    connections: Arc<Mutex<HashMap<String, TableConnection>>>,
    /// Under a test run, the databases of the test that is running.
    tests: Arc<Mutex<Option<test_databases::TestDatabases>>>,
}

impl TableDatabases {
    /// Drop every shared connection, so the next operation opens its
    /// database again.
    fn forget_connections(&self) {
        self.connections.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

#[derive(Clone)]
enum TableConnection {
    Sqlite(Arc<DbHandleInner>),
    /// The pool each operation borrows a connection from.
    Postgres(Arc<pool::PostgresPool>),
    /// The connection an `atomic:` block holds until it ends.
    PostgresHeld(Arc<tokio::sync::Mutex<pool::BorrowedPostgres>>),
}

/// Where a declared location points now.
pub fn resolve_location(location: &DatabaseLocation) -> Result<String, RuntimeError> {
    match location {
        DatabaseLocation::Path(path) => Ok(path.clone()),
        // A database's address can hold its password, which is a secret
        // from the moment the address is read.
        DatabaseLocation::Env(name) => std::env::var(name).inspect(|address| crate::known_secrets::note_address(address)).map_err(|_| {
            RuntimeError::Other(format!(
                "the database location comes from the environment variable `{name}`, which is not set"
            ))
        }),
    }
}

impl Runtime {
    /// The live SQLite connection `table` is stored in, for reading its
    /// catalog; `None` for a table on another engine.
    pub(crate) async fn sqlite_catalog_connection(&self, table: &TableRef<'_>) -> Result<Option<Arc<Mutex<rusqlite::Connection>>>, RuntimeError> {
        match self.table_connection(table).await? {
            TableConnection::Sqlite(handle) => self.db_registry().connection(handle.handle_id).map(Some),
            _ => Ok(None),
        }
    }

    /// The catalog of the PostgreSQL database `table` is stored in, read
    /// for `schemas` on a connection from the program's own pool; `None`
    /// for a table on another engine, and for a database that cannot be
    /// reached, which the presence check has already warned of.
    pub(crate) async fn postgres_catalog(&self, table: &TableRef<'_>, schemas: &[TableSchema]) -> Result<Option<postgres_catalog::CatalogSnapshot>, RuntimeError> {
        match self.table_connection(table).await? {
            TableConnection::Postgres(pool) => {
                let Ok(borrowed) = pool.borrow().await else { return Ok(None) };
                postgres_catalog::CatalogSnapshot::read(borrowed.connection(), schemas).await.map(Some)
            }
            _ => Ok(None),
        }
    }

    async fn table_connection(&self, table: &TableRef<'_>) -> Result<TableConnection, RuntimeError> {
        let location = self.located(table.database, table.location, table.engine)?;
        let id = format!("{}:{location}", table.engine.name());
        if let Some(transaction) = table.transaction {
            if transaction.id != id {
                return Err(RuntimeError::Other(format!(
                    "table `{}` is not in the database its `atomic:` block writes to",
                    table.name
                )));
            }
            // A replay serves every operation before reaching here.
            return transaction.connection.clone().ok_or_else(|| {
                RuntimeError::Other("an `atomic:` block has no connection outside a replay".into())
            });
        }
        self.shared_connection(&location, table.engine, |said| RuntimeError::DatabaseFailed {
            database: table.database.to_string(),
            message: format!("table `{}` does not exist in its database yet; {CREATE_TABLES_HINT}; the database {said}", table.name),
        })
    }

    /// The SQLite file of `table`'s database, when it names a plain file,
    /// for a refusal to name; `None` on another engine.
    pub(crate) fn sqlite_file_of(&self, table: &TableRef<'_>) -> Option<DatabaseFile> {
        if table.engine != TableEngine::Sqlite {
            return None;
        }
        DatabaseFile::of(&self.located(table.database, table.location, table.engine).ok()?)
    }

    /// Whether `table`'s database is one no migration can reach, because it
    /// is made empty each time it is opened (`database_file::starts_empty`).
    pub(crate) fn starts_empty(&self, table: &TableRef<'_>) -> bool {
        table.engine == TableEngine::Sqlite
            && self.located(table.database, table.location, table.engine).is_ok_and(|location| database_file::starts_empty(&location))
    }

    /// Open the SQLite database at `location` for tables, only when its
    /// file is there: a table never makes its database's file, which only
    /// a migration makes usable. `absent` words the failure from what
    /// [`DatabaseFile::said`] says of the missing file.
    pub(crate) fn open_sqlite_for_tables(&self, location: &str, absent: impl FnOnce(String) -> RuntimeError) -> Result<Arc<DbHandleInner>, RuntimeError> {
        match DatabaseFile::of(location) {
            None => self.db_registry().open(location),
            Some(file) if !file.exists() => Err(absent(file.said())),
            Some(_) => self.db_registry().open_existing(location),
        }
    }

    /// The connection every operation on a database shares: SQLite's
    /// handle, or Postgres's pool. `atomic:` blocks borrow from the same
    /// pool, so the declared `connections:` bounds them too. `absent`
    /// words the failure when a SQLite file is not there.
    fn shared_connection(&self, location: &str, engine: TableEngine, absent: impl FnOnce(String) -> RuntimeError) -> Result<TableConnection, RuntimeError> {
        let id = format!("{}:{location}", engine.name());
        if let Some(connection) = self.table_databases.connections.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
            return Ok(connection.clone());
        }
        let connection = match engine {
            TableEngine::Sqlite => TableConnection::Sqlite(self.open_sqlite_for_tables(location, absent)?),
            TableEngine::Postgres { tls, connections } => {
                TableConnection::Postgres(Arc::new(pool::PostgresPool::new(location.to_string(), tls, connections)))
            }
        };
        let mut connections = self.table_databases.connections.lock().unwrap_or_else(|e| e.into_inner());
        Ok(connections.entry(id).or_insert(connection).clone())
    }

    /// Run a write; the number of rows it changed. Its wait for a turn and
    /// its running time go to the operation's timing.
    async fn table_execute(&self, table: &TableRef<'_>, sql: &str, params: &[DbValue]) -> Result<u64, RuntimeError> {
        let asked = Instant::now();
        let (changed, waited) = match self.table_connection(table).await.map_err(|e| named(table, e))? {
            TableConnection::Sqlite(handle) => {
                let (result, waited) = self.db_registry().execute_queued_timed(&handle, sql, params).await;
                (result.map(|r| r.rows_affected), waited)
            }
            TableConnection::Postgres(pool) => {
                let borrowed = pool.borrow().await?;
                let waited = asked.elapsed();
                (borrowed.connection().execute(sql, params).await, waited)
            }
            TableConnection::PostgresHeld(held) => {
                let held = held.lock().await;
                let waited = asked.elapsed();
                (held.connection().execute(sql, params).await, waited)
            }
        };
        timing::record(waited, asked.elapsed().saturating_sub(waited));
        changed.map_err(|e| named(table, e))
    }

    /// Run a read; its rows in [`TableRef::columns`] order. Its wait for a
    /// connection and its running time go to the operation's timing.
    /// Check, once a run, that each embedding column of a Postgres table
    /// records the model the program reads it with (embeddings E3b): a
    /// pgvector value has no room for its model, so the migration history's
    /// record table holds it (`corvid_embedding_models`, embedding models
    /// MI-2). A history written before that table existed recorded the
    /// model in the column's comment, which is read when the table holds no
    /// record of the column, until a planned migration copies it in.
    /// `models` is each column, its model's name and its identity.
    /// A replay reads no database, so it checks nothing; SQLite values carry
    /// their own model.
    pub async fn check_embedding_models(&self, table: &TableRef<'_>, models: &[(String, String, String)]) -> Result<(), RuntimeError> {
        if !table.engine.is_postgres() || models.is_empty() || self.replay_source()?.is_some() {
            return Ok(());
        }
        let key = (table.database.to_string(), table.name.to_string());
        if self.checked_embedding_tables.lock().unwrap().contains(&key) {
            return Ok(());
        }
        let columns = vec!["text".to_string()];
        let kinds = [ColumnKind::Text];
        let text_of = TableRef { columns: &columns, kinds: &kinds, ..*table };
        let first_text = |rows: Vec<Row>| match rows.into_iter().next().and_then(|row| row.into_iter().next()) {
            Some(DbValue::Text(text)) => Some(text),
            _ => None,
        };
        // Whether the history has a record table: a statement naming one
        // that does not exist cannot even be planned.
        let has_record = first_text(
            self.table_select(
                &text_of,
                "SELECT to_regclass(quote_ident(current_schema()) || '.' || quote_ident($1))::text AS text",
                &[DbValue::Text(EMBEDDING_RECORD_TABLE.to_string())],
            )
            .await?,
        )
        .is_some();
        let record_sql = format!(
            "SELECT \"model_identity\" AS text FROM {} WHERE \"table_name\" = $1 AND \"column_name\" = $2",
            quote(EMBEDDING_RECORD_TABLE)
        );
        let comment_sql = "SELECT col_description(c.oid, a.attnum)::text AS text FROM pg_catalog.pg_class c \
                   JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
                   JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid \
                   WHERE n.nspname = current_schema() AND c.relname = $1 AND a.attname = $2";
        for (column, model, identity) in models {
            let key = [DbValue::Text(table.name.to_string()), DbValue::Text(column.clone())];
            let mut recorded = if has_record { first_text(self.table_select(&text_of, &record_sql, &key).await?) } else { None };
            if recorded.is_none() {
                recorded = first_text(self.table_select(&text_of, comment_sql, &key).await?)
                    .and_then(|comment| crate::embedding_column::comment_identity(&comment).map(str::to_string));
            }
            if recorded.as_deref() != Some(identity.as_str()) {
                let what = if recorded.is_some() { "records another model" } else { "records no model" };
                return Err(RuntimeError::Other(format!(
                    "column `{column}` of table `{}` {what}, so its vectors are not comparable with `{model}`'s; plan a migration with `corvid migrate plan`, or embed the text again into a column made for `{model}`",
                    table.name
                )));
            }
        }
        self.checked_embedding_tables.lock().unwrap().insert(key);
        Ok(())
    }

    async fn table_select(&self, table: &TableRef<'_>, sql: &str, params: &[DbValue]) -> Result<Vec<Row>, RuntimeError> {
        self.table_select_unnamed(table, sql, params).await.map_err(|e| named(table, e))
    }

    /// Whether `table` is absent from its database: declared in the
    /// program, and not created by a migration yet. `corvid serve` asks
    /// before it listens, so a program whose migrations were never
    /// applied refuses to start instead of failing its first request.
    ///
    /// A database that cannot be reached is the error, with the database
    /// named: nothing is known about its tables then. This reads no row
    /// and is no step of the program, so it is not recorded.
    pub async fn table_is_missing(&self, table: &TableRef<'_>) -> Result<bool, RuntimeError> {
        let sql = format!("SELECT 1 FROM {} LIMIT 0", quote(table.name));
        match self.table_select_unnamed(table, &sql, &[]).await {
            Ok(_) => Ok(false),
            Err(error) if is_missing_table(&error) => Ok(true),
            Err(error) => Err(named(table, error)),
        }
    }

    /// The first column `table` declares that its stored table does not
    /// have, if any: a column added in the source whose migration was not
    /// applied. `None` when every declared column is there, and when the
    /// table itself is missing, which [`Self::table_is_missing`] reports.
    ///
    /// A server asks before it listens, as it asks for a missing table: a
    /// program started ahead of its migration used to answer reads and
    /// fail the first write with the engine's own words. Reads no row.
    pub async fn table_lacks_column(&self, table: &TableRef<'_>) -> Result<Option<String>, RuntimeError> {
        // Each column is asked for through the table's alias. SQLite reads
        // a bare quoted name it cannot find as a piece of text, and would
        // answer with no error; a name with its table in front it refuses.
        let columns: Vec<String> = table.columns.iter().map(|column| format!("stored.{}", quote(column))).collect();
        let sql = format!("SELECT {} FROM {} AS stored LIMIT 0", columns.join(", "), quote(table.name));
        match self.table_select_unnamed(table, &sql, &[]).await {
            Ok(_) => Ok(None),
            Err(error) if is_missing_table(&error) => Ok(None),
            Err(error) => match missing_column(&error.to_string(), table.columns) {
                Some(column) => Ok(Some(column)),
                None => Err(named(table, error)),
            },
        }
    }

    /// [`Self::table_select`], with the failure as the engine gave it.
    async fn table_select_unnamed(&self, table: &TableRef<'_>, sql: &str, params: &[DbValue]) -> Result<Vec<Row>, RuntimeError> {
        let asked = Instant::now();
        let (rows, waited) = match self.table_connection(table).await? {
            // A SQLite read takes no turn in the writer queue.
            TableConnection::Sqlite(handle) => (
                self.db_registry()
                    .query_table_rows(handle.handle_id, sql, params)
                    .and_then(|rows| rows.rows.into_iter().map(|cells| ordered_row(table, cells)).collect()),
                Duration::ZERO,
            ),
            TableConnection::Postgres(pool) => {
                let borrowed = pool.borrow().await?;
                let waited = asked.elapsed();
                (borrowed.connection().select(sql, params, table.columns).await, waited)
            }
            TableConnection::PostgresHeld(held) => {
                let held = held.lock().await;
                let waited = asked.elapsed();
                (held.connection().select(sql, params, table.columns).await, waited)
            }
        };
        timing::record(waited, asked.elapsed().saturating_sub(waited));
        rows
    }

    /// `Shelf.get(key)`, with one value per key column.
    async fn table_get_live(&self, table: &TableRef<'_>, key: Vec<DbValue>) -> Result<Option<Row>, RuntimeError> {
        self.select_row(table, key).await
    }

    /// `Shelf.insert(row)`: `Ok` with the stored row (revision 1), or
    /// `Taken` with the row that holds its key or a `unique` value.
    async fn table_insert_live(&self, table: &TableRef<'_>, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let (columns, values) = split_revision(table, row)?;
        let mut values = bound_values(table, values)?;
        let names = columns.iter().map(|c| quote(c)).collect::<Vec<_>>().join(", ");
        let marks = values
            .iter()
            .enumerate()
            .map(|(i, value)| table.engine.mark(i + 1, table.kinds[i], value))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO {} ({names}, {}) VALUES ({marks}, 1) ON CONFLICT DO NOTHING",
            quote(table.name),
            quote(corvid_ast::TableDecl::REVISION_FIELD)
        );
        let inserted = self.table_execute(table, &sql, &values).await?;
        let key = key_values(table, &values)?;
        if inserted == 1 {
            values.push(DbValue::Integer(1));
            return Ok(Ok(values));
        }
        if let Some(existing) = self.select_row(table, key.clone()).await? {
            return Ok(Err(WriteConflict::Taken(existing)));
        }
        // Not the key: another row holds a `unique` value.
        match self.unique_holder(table, &values).await? {
            Some(holder) => Ok(Err(WriteConflict::Taken(holder))),
            None => Err(RuntimeError::Other(format!("table `{}`: an insert conflicted with a row that is gone", table.name))),
        }
    }

    /// `Card.add(...)` on a table whose one key is `numbered`: `values`
    /// are the row's other columns, in [`TableRef::columns`] order without
    /// the key and without `revision`. One statement stores the row and
    /// the database gives it the next number, so two writers never get
    /// the same one. `Ok` with the stored row (its number, revision 1), or
    /// `Taken` with the row that holds one of its `unique` values.
    async fn table_add_live(&self, table: &TableRef<'_>, values: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let key_index = match key_indices(table)?.as_slice() {
            [one] => *one,
            _ => return Err(RuntimeError::Other(format!("table `{}`: a numbered key stands alone", table.name))),
        };
        let stored: Vec<usize> = (0..table.columns.len() - 1).filter(|i| *i != key_index).collect();
        if values.len() != stored.len() {
            return Err(RuntimeError::Other(format!(
                "table `{}`: a new row has {} values for {} columns",
                table.name,
                values.len(),
                stored.len()
            )));
        }
        let connection = self.table_connection(table).await.map_err(|e| named(table, e))?;
        self.check_numbered_storage(table, &connection).await?;
        let values = values
            .into_iter()
            .zip(&stored)
            .map(|(value, column)| bound_value(table, *column, value))
            .collect::<Result<Vec<_>, _>>()?;
        let names = stored.iter().map(|column| quote(&table.columns[*column])).collect::<Vec<_>>();
        let marks = stored
            .iter()
            .enumerate()
            .map(|(n, column)| table.engine.mark(n + 1, table.kinds[*column], &values[n]))
            .collect::<Vec<_>>();
        let revision = quote(corvid_ast::TableDecl::REVISION_FIELD);
        let sql = if names.is_empty() {
            format!("INSERT INTO {} ({revision}) VALUES (1) ON CONFLICT DO NOTHING", quote(table.name))
        } else {
            format!(
                "INSERT INTO {} ({}, {revision}) VALUES ({}, 1) ON CONFLICT DO NOTHING",
                quote(table.name),
                names.join(", "),
                marks.join(", ")
            )
        };
        // The number the database gave, when it stored the row.
        let given = match connection {
            TableConnection::Sqlite(handle) => {
                let asked = Instant::now();
                let (result, waited) = self.db_registry().execute_queued_timed(&handle, &sql, &values).await;
                timing::record(waited, asked.elapsed().saturating_sub(waited));
                let result = result.map_err(|e| named(table, e))?;
                (result.rows_affected == 1).then_some(result.last_insert_rowid)
            }
            // PostgreSQL answers the number in the same statement.
            TableConnection::Postgres(_) | TableConnection::PostgresHeld(_) => {
                let key = [table.columns[key_index].clone()];
                let number = TableRef { columns: &key, kinds: &[ColumnKind::Integer], ..*table };
                let stored = self.table_select(&number, &format!("{sql} RETURNING {}", quote(&key[0])), &values).await?;
                match stored.first().and_then(|row| row.first()) {
                    Some(DbValue::Integer(number)) => Some(*number),
                    Some(other) => return Err(RuntimeError::Other(format!("table `{}`: the database numbered a new row with {other:?}, not a whole number", table.name))),
                    None => None,
                }
            }
        };
        // The whole row, in column order: the number where the key goes.
        let mut row = values;
        if let Some(number) = given {
            row.insert(key_index, DbValue::Integer(number));
            row.push(DbValue::Integer(1));
            return Ok(Ok(row));
        }
        // Nothing was stored, so no number was given: another row holds a
        // `unique` value. No row has the key `0`, so the holder is found
        // among all the others.
        row.insert(key_index, DbValue::Integer(0));
        match self.unique_holder(table, &row).await? {
            Some(holder) => Ok(Err(WriteConflict::Taken(holder))),
            None => Err(RuntimeError::Other(format!("table `{}`: a new row conflicted with a row that is gone", table.name))),
        }
    }

    /// Once a run: a numbered table is stored with `AUTOINCREMENT` on
    /// SQLite and an identity key on PostgreSQL, which is what keeps a
    /// deleted row's number from being given again. A table created before
    /// its key was declared `numbered` is not, and is refused by name here
    /// instead of quietly reusing numbers.
    async fn check_numbered_storage(&self, table: &TableRef<'_>, connection: &TableConnection) -> Result<(), RuntimeError> {
        let key = (table.database.to_string(), table.name.to_string());
        if self.checked_numbered_tables.lock().unwrap().contains(&key) {
            return Ok(());
        }
        // How the stored table was made: SQLite's `CREATE TABLE`, or
        // whether PostgreSQL's key column is an identity column.
        let stored: Vec<String> = match connection {
            TableConnection::Sqlite(handle) => self
                .db_registry()
                .query_table_rows(handle.handle_id, "SELECT \"sql\" AS text FROM sqlite_master WHERE type = 'table' AND name = ?1", &[DbValue::Text(table.name.to_string())])
                .map_err(|e| named(table, e))?
                .rows
                .iter()
                .filter_map(|row| row.get("text"))
                .map(|cell| format!("{cell:?}"))
                .collect(),
            TableConnection::Postgres(_) | TableConnection::PostgresHeld(_) => {
                let columns = vec!["text".to_string()];
                let text_of = TableRef { columns: &columns, kinds: &[ColumnKind::Text], ..*table };
                let key_column = table.keys.first().cloned().unwrap_or_default();
                self.table_select(
                    &text_of,
                    "SELECT c.is_identity::text AS text FROM information_schema.columns c WHERE c.table_schema = current_schema() AND c.table_name = $1 AND c.column_name = $2",
                    &[DbValue::Text(table.name.to_string()), DbValue::Text(key_column)],
                )
                .await?
                .into_iter()
                .filter_map(|row| match row.into_iter().next() {
                    Some(DbValue::Text(text)) => Some(text),
                    _ => None,
                })
                .collect()
            }
        };
        // No table at all is not a table made before `numbered`: the write
        // that follows fails as every operation on a missing table does,
        // and the check runs again once the table is there.
        if stored.is_empty() {
            return Ok(());
        }
        let numbered = match connection {
            TableConnection::Sqlite(_) => stored.iter().any(|created| schema::sqlite_creation_is_numbered(created)),
            _ => stored.iter().any(|identity| identity == "YES"),
        };
        if !numbered {
            return Err(RuntimeError::Other(format!(
                "table `{}` was created before its key was declared `numbered`, so the database would give a deleted row's number again; making an existing table numbered is not built yet. Create the table with its key already `numbered`",
                table.name
            )));
        }
        self.checked_numbered_tables.lock().unwrap().insert(key);
        Ok(())
    }

    /// `Shelf.save(row)`: `Ok` with the stored row and its new revision,
    /// or why not: `Changed` with the row stored now, `Deleted`, or
    /// `Taken` with the row that holds one of its `unique` values.
    async fn table_save_live(&self, table: &TableRef<'_>, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let revision = revision_of(table, &row)?;
        let (columns, values) = split_revision(table, row)?;
        let mut values = bound_values(table, values)?;
        let key = key_values(table, &values)?;
        let mark = |i: usize| table.engine.mark(i + 1, table.kinds[i], &values[i]);
        let assignments = columns
            .iter()
            .enumerate()
            .filter(|(_, c)| !table.keys.contains(c))
            .map(|(i, c)| format!("{} = {}", quote(c), mark(i)))
            .collect::<Vec<_>>()
            .join(", ");
        let matches_key = key_indices(table)?
            .into_iter()
            .map(|i| format!("{} = {}", quote(&table.columns[i]), mark(i)))
            .collect::<Vec<_>>()
            .join(" AND ");
        let revision_mark = table.engine.count_mark(values.len() + 1);
        let revision_column = quote(corvid_ast::TableDecl::REVISION_FIELD);
        let set = if assignments.is_empty() { String::new() } else { format!("{assignments}, ") };
        // A write that would give the row another row's `unique` values
        // changes nothing, so it can be reported as a value instead of a
        // database error that would end an `atomic:` block's transaction.
        let unique_free: String = table
            .unique
            .iter()
            .map(|rule| format!(" AND NOT EXISTS ({})", unique_holder_sql(table, rule, &mut |c| mark(column_index(table, c)))))
            .collect();
        let sql = format!(
            "UPDATE {} SET {set}{revision_column} = {revision_column} + 1 WHERE {matches_key} AND {revision_column} = {revision_mark}{unique_free}",
            quote(table.name),
        );
        let mut params = values.clone();
        params.push(DbValue::Integer(revision));
        let updated = self.table_execute(table, &sql, &params).await?;
        if updated == 1 {
            values.push(DbValue::Integer(revision + 1));
            return Ok(Ok(values));
        }
        let current = self.select_row(table, key.clone()).await?;
        // Still at the revision this write saw: what blocked it is the row
        // holding one of its `unique` values.
        if let Some(stored) = &current {
            if revision_of(table, stored)? == revision {
                if let Some(holder) = self.unique_holder(table, &values).await? {
                    return Ok(Err(WriteConflict::Taken(holder)));
                }
            }
        }
        Ok(Err(WriteConflict::stale(current)))
    }

    /// Another row (not the one with `key`) holding all of some `unique`
    /// rule's values in `values`, the row's columns without its revision.
    async fn unique_holder(&self, table: &TableRef<'_>, values: &[DbValue]) -> Result<Option<Row>, RuntimeError> {
        for rule in table.unique {
            let mut params = Vec::new();
            let mut mark_of = |column: &str| {
                let index = column_index(table, column);
                params.push(values[index].clone());
                table.engine.mark(params.len(), table.kinds[index], &values[index])
            };
            let sql = unique_holder_sql(table, rule, &mut mark_of).replacen("SELECT 1 ", &format!("SELECT {} ", table.engine.select_list(table)), 1);
            if let Some(holder) = self.table_select(table, &sql, &params).await?.into_iter().next() {
                return Ok(Some(holder));
            }
        }
        Ok(None)
    }

    /// `Shelf.delete(row)`: `Ok` with the deleted row, or `Changed` with
    /// the row stored now, or `Deleted` if it is already gone.
    async fn table_delete_live(&self, table: &TableRef<'_>, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let revision = revision_of(table, &row)?;
        let key = key_values(table, &row)?;
        let sql = format!(
            "DELETE FROM {} WHERE {} AND {} = {}",
            quote(table.name),
            key_condition(table, &key, 1)?,
            quote(corvid_ast::TableDecl::REVISION_FIELD),
            table.engine.count_mark(key.len() + 1),
        );
        let mut params = key.clone();
        params.push(DbValue::Integer(revision));
        let deleted = self.table_execute(table, &sql, &params).await?;
        if deleted == 1 {
            return Ok(Ok(row));
        }
        Ok(Err(WriteConflict::stale(self.select_row(table, key).await?)))
    }

    async fn select_row(&self, table: &TableRef<'_>, key: Vec<DbValue>) -> Result<Option<Row>, RuntimeError> {
        let sql = format!(
            "SELECT {} FROM {} WHERE {}",
            table.engine.select_list(table),
            quote(table.name),
            key_condition(table, &key, 1)?,
        );
        Ok(self.table_select(table, &sql, &key).await?.into_iter().next())
    }
}

/// `SELECT 1 FROM Table AS holder WHERE` each of `rule`'s columns equals
/// the value `mark` binds, and the key is not the row's own: another row
/// holding the rule's values. A missing value never matches, so rows
/// missing one of a rule's values never conflict, as in a unique index.
fn unique_holder_sql(table: &TableRef<'_>, rule: &[String], mark: &mut dyn FnMut(&str) -> String) -> String {
    let equal = rule
        .iter()
        .map(|column| format!("\"holder\".{} = {}", quote(column), mark(column)))
        .collect::<Vec<_>>()
        .join(" AND ");
    let own_key = table
        .keys
        .iter()
        .map(|column| format!("\"holder\".{} = {}", quote(column), mark(column)))
        .collect::<Vec<_>>()
        .join(" AND ");
    format!("SELECT 1 FROM {} AS \"holder\" WHERE {equal} AND NOT ({own_key})", quote(table.name))
}

fn column_index(table: &TableRef<'_>, column: &str) -> usize {
    table.columns.iter().position(|c| c == column).expect("a unique or key column is one of the table's columns")
}

/// A result row's cells in [`TableRef::columns`] order.
///
/// A column the result does not carry is one the stored table does not
/// have: SQLite reads a quoted name it cannot find as a piece of text, and
/// answers with no error and a cell under another name. It was once read
/// as `Null`, so an optional column that was never migrated read as `None`
/// in every row, and any other was said to "hold Null". It is the failure
/// [`absent_column`] words.
fn ordered_row(table: &TableRef<'_>, mut cells: std::collections::BTreeMap<String, crate::db::DbCell>) -> Result<Row, RuntimeError> {
    table
        .columns
        .iter()
        .map(|column| cells.remove(column).map(|cell| cell.value).ok_or_else(|| RuntimeError::Other(absent_column(table.name, column))))
        .collect()
}

/// What a failed operation says of a column the program declares and the
/// stored table does not have, in the words the start check refuses with
/// (`presence`): the table, the column, and the commands that add it.
fn absent_column(table: &str, column: &str) -> String {
    format!("table `{table}` has no column `{column}` yet; {CREATE_TABLES_HINT}")
}

/// The row without its trailing revision, with the matching column names.
fn split_revision<'t>(table: &'t TableRef<'_>, mut row: Row) -> Result<(&'t [String], Row), RuntimeError> {
    if row.len() != table.columns.len() {
        return Err(RuntimeError::Other(format!(
            "table `{}`: a row has {} values for {} columns",
            table.name,
            row.len(),
            table.columns.len()
        )));
    }
    row.pop();
    Ok((&table.columns[..table.columns.len() - 1], row))
}

fn revision_of(table: &TableRef<'_>, row: &Row) -> Result<i64, RuntimeError> {
    match row.last() {
        Some(DbValue::Integer(revision)) => Ok(*revision),
        _ => Err(RuntimeError::Other(format!("table `{}`: a row has no revision", table.name))),
    }
}

/// Where each key column sits in [`TableRef::columns`], in key order.
fn key_indices(table: &TableRef<'_>) -> Result<Vec<usize>, RuntimeError> {
    table
        .keys
        .iter()
        .map(|key| {
            table
                .columns
                .iter()
                .position(|c| c == key)
                .ok_or_else(|| RuntimeError::Other(format!("table `{}` has no key column `{key}`", table.name)))
        })
        .collect()
}

/// A row's key values, in key order.
fn key_values(table: &TableRef<'_>, row: &[DbValue]) -> Result<Vec<DbValue>, RuntimeError> {
    key_indices(table)?
        .into_iter()
        .map(|i| {
            row.get(i)
                .cloned()
                .ok_or_else(|| RuntimeError::Other(format!("table `{}`: a row has no key value", table.name)))
        })
        .collect()
}

/// `k1 = $first AND k2 = $first+1 ...`, matching a row by its key.
fn key_condition(table: &TableRef<'_>, key: &[DbValue], first: usize) -> Result<String, RuntimeError> {
    let indices = key_indices(table)?;
    if key.len() != indices.len() {
        return Err(RuntimeError::Other(format!(
            "table `{}`: a key has {} values for {} key columns",
            table.name,
            key.len(),
            indices.len()
        )));
    }
    Ok(indices
        .iter()
        .zip(key)
        .enumerate()
        .map(|(n, (i, value))| format!("{} = {}", quote(&table.columns[*i]), table.engine.mark(first + n, table.kinds[*i], value)))
        .collect::<Vec<_>>()
        .join(" AND "))
}

/// A row's values as each is bound to its column on the table's engine
/// (`TableEngine::bind`).
fn bound_values(table: &TableRef<'_>, values: Vec<DbValue>) -> Result<Vec<DbValue>, RuntimeError> {
    values.into_iter().enumerate().map(|(column, value)| bound_value(table, column, value)).collect()
}

/// A value as it is bound to the column at `column`. PostgreSQL stores no
/// text with a NUL character, and says so without the column or a word a
/// person can act on ("invalid byte sequence for encoding "UTF8": 0x00"),
/// so it is refused here, naming both. Text a request brings has none; a
/// model's answer or a Python function's result can.
fn bound_value(table: &TableRef<'_>, column: usize, value: DbValue) -> Result<DbValue, RuntimeError> {
    if table.engine.is_postgres() && matches!(&value, DbValue::Text(text) if text.contains('\0')) {
        let said = format!("the text for column `{}` of table `{}` holds {}", table.columns[column], table.name, postgres::NUL_IN_TEXT);
        return Err(named(table, RuntimeError::Other(said)));
    }
    table.engine.bind(table.kinds[column], value)
}

/// A failure of a database's connection or transaction, with the
/// database named: an outage `try` can retry or catch.
fn named_database(database: &str, error: RuntimeError) -> RuntimeError {
    match error {
        already @ RuntimeError::DatabaseFailed { .. } => already,
        other => RuntimeError::DatabaseFailed { database: database.to_string(), message: other.to_string() },
    }
}

/// What creates a declared table its database does not hold yet: the one
/// wording, for a failed operation and for `corvid serve`'s refusal to
/// start.
pub const CREATE_TABLES_HINT: &str = "run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`";

/// Whether a statement failed because its table is not in the database.
/// SQLite says so in these words, and the Postgres bridge words its
/// `undefined_table` failure the same way. A failure that already names
/// its database is an outage, never this.
fn is_missing_table(error: &RuntimeError) -> bool {
    !matches!(error, RuntimeError::DatabaseFailed { .. }) && error.to_string().contains("no such table")
}

/// The declared column an engine's failure says is not there: SQLite's
/// `no such column: note`, Postgres's `column "note" does not exist`.
/// Only a name the table declares is taken, so nothing else in the
/// engine's text is ever read as one.
fn missing_column(engine_said: &str, declared: &[String]) -> Option<String> {
    // The name the engine points at: what follows SQLite's phrase for a
    // read (`no such column:`) or for a write (`has no column named`), or
    // what stands between Postgres's `column` and `does not exist`. The
    // rest of the text may quote the whole statement, with every column
    // in it.
    let sqlite = engine_said.split_once("no such column:").or_else(|| engine_said.split_once("has no column named"));
    let pointed_at = match sqlite {
        Some((_, after)) => after,
        None => engine_said.split_once("does not exist")?.0.rsplit_once("column")?.1,
    };
    let name = pointed_at
        .split_whitespace()
        .next()?
        .rsplit('.')
        .next()?
        .trim_matches(|c: char| !(c.is_alphanumeric() || c == '_'));
    declared.iter().find(|column| column.as_str() == name).cloned()
}

/// A table operation's failure, with its database named, and a missing
/// table told the commands that create it.
fn named(table: &TableRef<'_>, error: RuntimeError) -> RuntimeError {
    if let RuntimeError::DatabaseFailed { .. } = error {
        return error;
    }
    let text = error.to_string();
    let message = if is_missing_table(&error) {
        format!("table `{}` does not exist in its database yet; {CREATE_TABLES_HINT}", table.name)
    } else if let Some(column) = missing_column(&text, table.columns) {
        absent_column(table.name, &column)
    } else {
        text
    };
    RuntimeError::DatabaseFailed { database: table.database.to_string(), message }
}

#[cfg(test)]
mod missing_column_tests {
    use super::missing_column;

    /// The column named is the one the engine points at, never another
    /// that happens to be in the text, and never a name the table does
    /// not declare.
    #[test]
    fn the_column_an_engine_points_at_is_read_from_its_own_words() {
        let declared = ["id".to_string(), "subject".to_string(), "note".to_string(), "revision".to_string()];
        let sqlite = "std.db sqlite error: no such column: stored.note in SELECT stored.\"id\", stored.\"subject\", stored.\"note\" FROM \"Ticket\" AS stored LIMIT 0 at offset 37";
        assert_eq!(missing_column(sqlite, &declared).as_deref(), Some("note"));
        let postgres = "db error: ERROR: column stored.note does not exist";
        assert_eq!(missing_column(postgres, &declared).as_deref(), Some("note"));
        assert_eq!(missing_column("db error: ERROR: column \"note\" does not exist", &declared).as_deref(), Some("note"));
        assert_eq!(missing_column("no such column: stored.other", &declared), None);
        assert_eq!(missing_column("database is locked", &declared), None);
        let sqlite_write = "std.db sqlite error: table Ticket has no column named note in INSERT INTO \"Ticket\" (\"id\", \"subject\", \"note\")";
        assert_eq!(missing_column(sqlite_write, &declared).as_deref(), Some("note"));
    }

    /// SQLite answers a read that names a column the table does not have
    /// with a cell under the quoted name and no error. The row is refused
    /// with the column called absent and the commands that add it, never
    /// read as holding `Null`.
    #[test]
    fn a_column_the_result_does_not_carry_is_called_absent_not_null() {
        use super::{ordered_row, ColumnKind, TableEngine, TableRef};
        use crate::db::{DbCell, DbValue};
        let columns = ["id".to_string(), "title".to_string(), "category".to_string(), "revision".to_string()];
        let keys = ["id".to_string()];
        let kinds = [ColumnKind::Integer, ColumnKind::Text, ColumnKind::Text, ColumnKind::Integer];
        let location = corvid_ast::DatabaseLocation::Path("books.sqlite".into());
        let table = TableRef { name: "Book", database: "library", keys: &keys, columns: &columns, kinds: &kinds, unique: &[], location: &location, engine: TableEngine::Sqlite, transaction: None, row_key: None };
        let cell = |value: DbValue| DbCell { kind: String::new(), value, redacted: false };
        // What SQLite gives for `SELECT "id", "title", "category", "revision"`
        // on a table with no `category`: the name, quoted, and its text.
        let given = |category: &str| -> std::collections::BTreeMap<String, DbCell> {
            [("id", cell(DbValue::Integer(1))), ("title", cell(DbValue::Text("Dune".into()))), (category, cell(DbValue::Text("category".into()))), ("revision", cell(DbValue::Integer(1)))]
                .into_iter()
                .map(|(name, cell)| (name.to_string(), cell))
                .collect()
        };
        let refused = ordered_row(&table, given("\"category\"")).unwrap_err().to_string();
        assert!(
            refused.ends_with("table `Book` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"),
            "{refused}"
        );
        assert!(!refused.contains("Null"), "{refused}");
        // A column that is there and holds nothing is still read.
        let mut there = given("category");
        there.insert("category".to_string(), cell(DbValue::Null));
        assert_eq!(ordered_row(&table, there).unwrap()[2], DbValue::Null);
    }

    /// Text PostgreSQL cannot store is refused with its column and what to
    /// do. SQLite stores it, as before.
    #[test]
    fn text_with_a_nul_names_its_column_on_postgres() {
        use super::{bound_values, ColumnKind, TableEngine, TableRef};
        use crate::db::DbValue;
        let columns = ["id".to_string(), "note".to_string(), "revision".to_string()];
        let keys = ["id".to_string()];
        let kinds = [ColumnKind::Integer, ColumnKind::Text, ColumnKind::Integer];
        let location = corvid_ast::DatabaseLocation::Path("desk".into());
        let bound = |engine, note: &str| {
            let table = TableRef { name: "Ticket", database: "desk", keys: &keys, columns: &columns, kinds: &kinds, unique: &[], location: &location, engine, transaction: None, row_key: None };
            bound_values(&table, vec![DbValue::Integer(1), DbValue::Text(note.into())]).map_err(|error| error.to_string())
        };
        let postgres = TableEngine::Postgres { tls: false, connections: 1 };
        let refused = bound(postgres, "a\0b").unwrap_err();
        assert!(refused.contains("database `desk`") && refused.contains("the text for column `note` of table `Ticket` holds a NUL character"), "{refused}");
        assert!(refused.ends_with(r#"take it out first, with `text.replace("\0", "")`"#), "{refused}");
        assert!(!refused.contains('\0'), "the text itself is not shown: {refused:?}");
        assert!(bound(postgres, "ab").is_ok());
        assert_eq!(bound(TableEngine::Sqlite, "a\0b").unwrap()[1], DbValue::Text("a\0b".into()));
    }

    /// An engine's own refusal of a column that is not there is worded the
    /// same way, with the database named.
    #[test]
    fn an_engine_s_refusal_of_an_absent_column_names_the_migrate_commands() {
        use super::{named, ColumnKind, TableEngine, TableRef};
        let columns = ["id".to_string(), "note".to_string(), "revision".to_string()];
        let keys = ["id".to_string()];
        let kinds = [ColumnKind::Integer, ColumnKind::Text, ColumnKind::Integer];
        let location = corvid_ast::DatabaseLocation::Path("desk.sqlite".into());
        let table = TableRef { name: "Ticket", database: "desk", keys: &keys, columns: &columns, kinds: &kinds, unique: &[], location: &location, engine: TableEngine::Sqlite, transaction: None, row_key: None };
        for engine_said in ["db error: ERROR: column \"note\" does not exist", "std.db sqlite error: table Ticket has no column named note"] {
            let said = named(&table, crate::errors::RuntimeError::Other(engine_said.to_string())).to_string();
            assert!(
                said.contains("database `desk`") && said.ends_with("table `Ticket` has no column `note` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`"),
                "{said}"
            );
        }
    }
}
