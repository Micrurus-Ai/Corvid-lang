//! `atomic:` blocks (B09 P7a): table writes that commit together or not
//! at all.
//!
//! A transaction runs on its own connection, so no other agent's
//! statements land inside it. On SQLite it also holds the file's writer
//! turn from `BEGIN IMMEDIATE` to its end: other writers wait in the
//! registry's queue instead of on SQLite's lock, where they could
//! deadlock against the open transaction. On Postgres the connection is
//! opened for the block and closed after it.
//!
//! The begin, commit and rollback are recorded in the trace as table
//! calls named `table:<database>.begin`, `.commit` and `.rollback`, so a
//! replay shows where a transaction started and how it ended; a replay
//! serves them from the trace and never opens the database.

use super::{named_database, TableConnection, TableEngine};
use crate::db::DbValue;
use crate::errors::RuntimeError;
use crate::Runtime;
use corvid_ast::DatabaseLocation;
use serde_json::Value as J;
use std::sync::Arc;

/// An open `atomic:` block's transaction.
pub struct TableTransaction {
    /// The database's connection identity, as table operations name it.
    pub(super) id: String,
    database: String,
    /// Its engine: on Postgres the commit tells other processes itself.
    engine: TableEngine,
    /// `None` during a replay, which never opens the database.
    pub(super) connection: Option<TableConnection>,
    _writer_turn: Option<tokio::sync::OwnedMutexGuard<()>>,
    /// The tables written inside the block, announced at commit (B14).
    pub(super) written: super::live::WrittenTables,
    /// What the block's operations answered, for a held request's record
    /// (`crate::held_record`): written to the record when the block
    /// commits, and forgotten if it rolls back, so the record never says a
    /// write happened that was undone.
    held_records: std::sync::Mutex<Vec<(String, J)>>,
    /// Whether a durable job has written a record in this transaction
    /// (`super::job_record`): its later operations are recorded here too.
    records_job: std::sync::atomic::AtomicBool,
}

impl TableTransaction {
    /// The database the block writes to, as the source names it.
    pub fn database(&self) -> &str {
        &self.database
    }

    /// Keep an operation's answer for the held request's record, or the
    /// durable job's, until the block commits.
    pub(crate) fn hold_for_record(&self, label: String, outcome: J) {
        self.held_records.lock().unwrap().push((label, outcome));
    }

    /// The answers held so far, for a durable job's first write in the
    /// block to record with itself.
    pub(crate) fn take_held_records(&self) -> Vec<(String, J)> {
        std::mem::take(&mut *self.held_records.lock().unwrap())
    }

    /// Whether a durable job has recorded a write in this transaction.
    pub(crate) fn records_a_job(&self) -> bool {
        self.records_job.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(crate) fn record_a_job(&self) {
        self.records_job.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl std::fmt::Debug for TableTransaction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableTransaction").field("database", &self.database).finish_non_exhaustive()
    }
}

impl Runtime {
    /// Begin the transaction for an `atomic:` block on `database`.
    pub async fn table_begin(
        &self,
        database: &str,
        location: &DatabaseLocation,
        engine: TableEngine,
    ) -> Result<TableTransaction, RuntimeError> {
        let resolved = self.located(database, location, engine)?;
        let id = format!("{}:{resolved}", engine.name());
        let mut opened = None;
        self.recorded_table_call(&format!("table:{database}.begin"), Vec::new(), || async {
            opened = Some(self.open_transaction(&resolved, engine).await.map_err(|e| named_database(database, e))?);
            Ok(J::Null)
        })
        .await?;
        let (connection, writer_turn) = match opened {
            Some((connection, turn)) => (Some(connection), turn),
            None => (None, None),
        };
        Ok(TableTransaction {
            id,
            database: database.to_string(),
            engine,
            connection,
            _writer_turn: writer_turn,
            written: Default::default(),
            held_records: Default::default(),
            records_job: Default::default(),
        })
    }

    /// A transaction that is no `atomic:` block of the program's, so it is
    /// not in the trace: the one a durable job's write runs in with its
    /// record (`super::job_record`).
    pub(crate) async fn begin_unrecorded(&self, database: &str, location: &DatabaseLocation, engine: TableEngine) -> Result<TableTransaction, RuntimeError> {
        let resolved = self.located(database, location, engine)?;
        let (connection, writer_turn) = self.open_transaction(&resolved, engine).await.map_err(|e| named_database(database, e))?;
        Ok(TableTransaction {
            id: format!("{}:{resolved}", engine.name()),
            database: database.to_string(),
            engine,
            connection: Some(connection),
            _writer_turn: writer_turn,
            written: Default::default(),
            held_records: Default::default(),
            records_job: Default::default(),
        })
    }

    /// Commit an `atomic:` block's writes.
    pub async fn table_commit(&self, transaction: TableTransaction) -> Result<(), RuntimeError> {
        let database = transaction.database.clone();
        let told_by_the_database = transaction.engine.is_postgres();
        let written = transaction.written.take();
        let held_records = transaction.take_held_records();
        let recorded_a_job = transaction.records_a_job();
        // Other processes on Postgres hear of the block through a
        // notification sent inside it, which Postgres delivers only if
        // the block commits (RT-6).
        let notify = (!written.tables.is_empty())
            .then(|| super::shared_commits::notify_statement(&self.instance_id, &database, &written.tables, &written.rows));
        self.end_transaction(transaction, "commit", "COMMIT", notify).await?;
        // Only now are the block's writes visible, so only now announced.
        self.announce_commit(&database, written, told_by_the_database);
        if recorded_a_job {
            self.job_records_committed(&database);
        }
        // And only now did they happen, so only now recorded: in the held
        // request's record, or for a durable job's block that wrote
        // nothing, in the job's journal.
        for (label, outcome) in held_records {
            self.journal_record(&label, &outcome)?;
        }
        Ok(())
    }

    /// Commit a transaction begun with [`Self::begin_unrecorded`]. Other
    /// processes on Postgres are told of what it noted as written; this
    /// process's own subscribers are told by the caller.
    pub(crate) async fn commit_unrecorded(&self, transaction: TableTransaction) -> Result<(), RuntimeError> {
        let written = transaction.written.take();
        let recorded_a_job = transaction.records_a_job();
        let notify = (!written.tables.is_empty())
            .then(|| super::shared_commits::notify_statement(&self.instance_id, &transaction.database, &written.tables, &written.rows));
        let TableTransaction { database, connection, _writer_turn, .. } = transaction;
        self.run_ending(&database, &connection, "COMMIT", &notify).await?;
        drop(_writer_turn);
        if recorded_a_job {
            self.job_records_committed(&database);
        }
        Ok(())
    }

    /// Undo a transaction begun with [`Self::begin_unrecorded`].
    pub(crate) async fn rollback_unrecorded(&self, transaction: TableTransaction) -> Result<(), RuntimeError> {
        let TableTransaction { database, connection, _writer_turn, .. } = transaction;
        let ended = self.run_ending(&database, &connection, "ROLLBACK", &None).await;
        drop(_writer_turn);
        ended
    }

    /// Undo an `atomic:` block's writes.
    pub async fn table_rollback(&self, transaction: TableTransaction) -> Result<(), RuntimeError> {
        self.end_transaction(transaction, "rollback", "ROLLBACK", None).await
    }

    async fn open_transaction(
        &self,
        location: &str,
        engine: TableEngine,
    ) -> Result<(TableConnection, Option<tokio::sync::OwnedMutexGuard<()>>), RuntimeError> {
        match engine {
            TableEngine::Sqlite => {
                // A connection of its own, opened before taking the turn.
                let handle = self.open_sqlite_for_tables(location, |said| RuntimeError::Other(format!("the database {said}")))?;
                let turn = handle.hold_writer_turn().await;
                self.db_registry().execute(handle.handle_id, "BEGIN IMMEDIATE", &[])?;
                Ok((TableConnection::Sqlite(handle), turn))
            }
            TableEngine::Postgres { .. } => {
                // A connection from the database's pool, held until the
                // block ends; a block waits its turn when all are in use.
                let TableConnection::Postgres(pool) = self.shared_connection(location, engine, RuntimeError::Other)? else {
                    return Err(RuntimeError::Other("a Postgres database has no connection pool".into()));
                };
                let mut borrowed = pool.borrow().await?;
                // From before the transaction is asked for until the block
                // ends, nobody else may have the connection: a block
                // dropped where it waits (its caller left, or its request
                // ran out of time) may leave a transaction open on it, and
                // closing it rolls that back. The wait for `BEGIN` itself
                // is one of those: the server may have begun already.
                borrowed.discard();
                borrowed.connection().execute("BEGIN", &[]).await?;
                Ok((TableConnection::PostgresHeld(Arc::new(tokio::sync::Mutex::new(borrowed))), None))
            }
        }
    }

    async fn end_transaction(
        &self,
        transaction: TableTransaction,
        op: &str,
        sql: &str,
        notify: Option<(&'static str, [DbValue; 5])>,
    ) -> Result<(), RuntimeError> {
        let TableTransaction { database, connection, _writer_turn, .. } = transaction;
        self.recorded_table_call(&format!("table:{database}.{op}"), Vec::new(), || async {
            self.run_ending(&database, &connection, sql, &notify).await?;
            Ok(J::Null)
        })
        .await?;
        // The writer turn is released only now, after the commit or
        // rollback has finished.
        drop(_writer_turn);
        Ok(())
    }

    /// Run a transaction's `COMMIT` or `ROLLBACK` on its connection, after
    /// the notification a commit carries on Postgres.
    async fn run_ending(
        &self,
        database: &str,
        connection: &Option<TableConnection>,
        sql: &str,
        notify: &Option<(&'static str, [DbValue; 5])>,
    ) -> Result<(), RuntimeError> {
        match connection {
            Some(TableConnection::Sqlite(handle)) => {
                self.db_registry().execute(handle.handle_id, sql, &[]).map_err(|e| named_database(database, e))?;
            }
            Some(TableConnection::PostgresHeld(held)) => {
                let mut borrowed = held.lock().await;
                if let Some((notify, params)) = notify {
                    if let Err(error) = borrowed.connection().execute(notify, params).await {
                        // Nothing is committed: the block fails whole.
                        let _ = borrowed.connection().execute("ROLLBACK", &[]).await;
                        borrowed.discard();
                        return Err(named_database(database, error));
                    }
                }
                if let Err(error) = borrowed.connection().execute(sql, &[]).await {
                    // The transaction may still be open on it.
                    borrowed.discard();
                    return Err(named_database(database, error));
                }
                borrowed.keep();
            }
            Some(TableConnection::Postgres(_)) => {
                return Err(RuntimeError::Other(format!("the `atomic:` block on `{database}` holds no connection")));
            }
            None => {}
        }
        Ok(())
    }
}
