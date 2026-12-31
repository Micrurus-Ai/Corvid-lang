//! The record of a durable job's table writes, kept in the table's own
//! database (`docs/proposals/a-retried-job-writes-its-row-once.md`).
//!
//! A job that runs again must not write what an earlier attempt wrote. The
//! job's journal is a row of the queue's database, and a table is in the
//! program's: two stores, so a job stopped between a write and its journal
//! row would write again. A write's record is therefore a row of
//! [`JOB_RECORD_TABLE`] in the same database as the table, written in the
//! same transaction as the write. Either both are there or neither is.
//!
//! - A write outside an `atomic:` block runs in a transaction of its own
//!   with its record.
//! - A write inside a block is recorded in the block's transaction, and
//!   with it every read the block made before it, so a block that
//!   committed is answered whole and one that was undone left nothing.
//! - A read outside a block, and the reads of a block that wrote nothing,
//!   are recorded in the job's journal (`runtime/job_journal.rs`): a read
//!   changes nothing, so it has nothing to commit with.
//!
//! An operation is named as the journal names a call
//! (`call/table:<Table>.<op>/<fingerprint>/<occurrence>`), and what is
//! recorded is the outcome a trace records for it. A job is named by its
//! queue and its number (`crate::queue::identity`): this database outlives
//! a queue's file, and each queue numbers its jobs from one.

use super::schema::quote;
use super::transaction::TableTransaction;
use super::{ColumnKind, TableRef};
use crate::db::DbValue;
use crate::errors::RuntimeError;
use crate::runtime::DurableJobContext;
use crate::Runtime;
use serde_json::Value as J;
use std::collections::HashMap;

/// The table holding each durable job's recorded writes: the job, the
/// operation's label, and its outcome as JSON text.
pub const JOB_RECORD_TABLE: &str = "corvid_job_writes";

/// The statement creating [`JOB_RECORD_TABLE`], the same on both engines.
pub fn create_job_record_table_sql() -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {} (\n    \"job\" TEXT NOT NULL,\n    \"label\" TEXT NOT NULL,\n    \"outcome\" TEXT NOT NULL,\n    PRIMARY KEY (\"job\", \"label\")\n);",
        quote(JOB_RECORD_TABLE)
    )
}

/// What one attempt of a job has read of its records in one database.
#[derive(Debug, Default, Clone)]
pub(crate) struct DatabaseRecords {
    /// Whether [`JOB_RECORD_TABLE`] is there.
    exists: bool,
    /// What earlier attempts recorded, by label.
    recorded: HashMap<String, J>,
}

/// A job's records in each database its attempt has reached, by the
/// database's name.
pub(crate) type JobTableRecords = std::sync::Arc<std::sync::Mutex<HashMap<String, DatabaseRecords>>>;

const RECORD_COLUMNS: [&str; 2] = ["label", "outcome"];

impl Runtime {
    /// The record table of `table`'s database, as an operation addresses
    /// a table, on the connection `table`'s operation uses.
    fn job_record_target<'t>(table: &TableRef<'t>, columns: &'t [String], kinds: &'t [ColumnKind]) -> TableRef<'t> {
        TableRef { name: JOB_RECORD_TABLE, keys: &[], columns, kinds, unique: &[], row_key: None, ..*table }
    }

    /// What an earlier attempt of `job` recorded under `label` in
    /// `table`'s database. The job's records there are read once an
    /// attempt, on the connection the operation itself uses.
    pub(crate) async fn job_record_of(&self, job: &DurableJobContext, table: &TableRef<'_>, label: &str) -> Result<Option<J>, RuntimeError> {
        if let Some(records) = job.table_records.lock().unwrap().get(table.database) {
            return Ok(records.recorded.get(label).cloned());
        }
        let records = self.read_job_records(job, table).await?;
        let found = records.recorded.get(label).cloned();
        job.table_records.lock().unwrap().entry(table.database.to_string()).or_insert(records);
        Ok(found)
    }

    async fn read_job_records(&self, job: &DurableJobContext, table: &TableRef<'_>) -> Result<DatabaseRecords, RuntimeError> {
        let text = vec!["text".to_string()];
        let name = [DbValue::Text(JOB_RECORD_TABLE.to_string())];
        // Asked of the catalog, so a database with no record table yet is
        // an answer and not a failed statement, which would end a
        // PostgreSQL transaction.
        let exists_sql = if table.engine.is_postgres() {
            "SELECT to_regclass(quote_ident(current_schema()) || '.' || quote_ident($1))::text AS text"
        } else {
            "SELECT \"name\" AS text FROM sqlite_master WHERE type = 'table' AND name = ?1"
        };
        let exists = self
            .table_select(&Self::job_record_target(table, &text, &[ColumnKind::Text]), exists_sql, &name)
            .await?
            .into_iter()
            .any(|row| matches!(row.first(), Some(DbValue::Text(_))));
        if !exists {
            return Ok(DatabaseRecords::default());
        }
        let columns = RECORD_COLUMNS.map(str::to_string);
        let kinds = [ColumnKind::Text, ColumnKind::Text];
        let target = Self::job_record_target(table, &columns, &kinds);
        let names = job.record_names()?;
        let under: Vec<DbValue> = std::iter::once(&names.name).chain(&names.earlier).map(|name| DbValue::Text(name.clone())).collect();
        let marks: Vec<String> = under.iter().enumerate().map(|(at, name)| table.engine.mark(at + 1, ColumnKind::Text, name)).collect();
        let sql = format!("SELECT \"label\", \"outcome\" FROM {} WHERE \"job\" IN ({})", quote(JOB_RECORD_TABLE), marks.join(", "));
        let mut recorded = HashMap::new();
        for row in self.table_select(&target, &sql, &under).await? {
            let (Some(DbValue::Text(label)), Some(DbValue::Text(outcome))) = (row.first(), row.get(1)) else {
                return Err(unreadable(table, "a row is not two texts"));
            };
            let outcome = serde_json::from_str(outcome).map_err(|error| unreadable(table, &error.to_string()))?;
            recorded.insert(label.clone(), outcome);
        }
        Ok(DatabaseRecords { exists: true, recorded })
    }

    /// Record `outcome` under `label` in the transaction `table`'s
    /// operation ran in, with every read the transaction held back until
    /// its first write. The record table is made in the same transaction
    /// if the database has none.
    pub(crate) async fn job_record_write(&self, job: &DurableJobContext, table: &TableRef<'_>, label: &str, outcome: &J) -> Result<(), RuntimeError> {
        let Some(transaction) = table.transaction else {
            return Err(RuntimeError::Other(format!("a job's write to `{}` is recorded in the write's transaction, and it has none", table.name)));
        };
        let columns = RECORD_COLUMNS.map(str::to_string);
        let kinds = [ColumnKind::Text, ColumnKind::Text];
        let target = Self::job_record_target(table, &columns, &kinds);
        let failed = |error: RuntimeError| {
            RuntimeError::Other(format!(
                "nothing was kept of the job's operation on `{}`, because its record could not be written. A durable job records each write in the table `{JOB_RECORD_TABLE}` of the same database, in the same transaction, so that a job that runs again does not write twice. The database said: {error}. If its role may not create a table, create `{JOB_RECORD_TABLE}` once with a role that may; the statement is in the tables reference, under \"In a durable job\"",
                table.name
            ))
        };
        if !transaction.records_a_job() {
            let known = job.table_records.lock().unwrap().get(table.database).is_some_and(|records| records.exists);
            if !known {
                self.table_execute(&target, &create_job_record_table_sql(), &[]).await.map_err(failed)?;
            }
            transaction.record_a_job();
        }
        let mut rows = transaction.take_held_records();
        rows.push((label.to_string(), outcome.clone()));
        for (label, outcome) in rows {
            let values = [DbValue::Text(job.record_names()?.name.clone()), DbValue::Text(label), DbValue::Text(outcome.to_string())];
            let marks: Vec<String> = values.iter().enumerate().map(|(at, value)| table.engine.mark(at + 1, ColumnKind::Text, value)).collect();
            let sql = format!("INSERT INTO {} (\"job\", \"label\", \"outcome\") VALUES ({})", quote(JOB_RECORD_TABLE), marks.join(", "));
            self.table_execute(&target, &sql, &values).await.map_err(failed)?;
        }
        Ok(())
    }

    /// A transaction that recorded a job's writes committed: the record
    /// table is in `database` from now on.
    pub(crate) fn job_records_committed(&self, database: &str) {
        if let Some(job) = self.durable_job() {
            job.table_records.lock().unwrap().entry(database.to_string()).or_default().exists = true;
        }
    }

    /// Make a job's write outside an `atomic:` block in a transaction of
    /// its own, with its record: `write` runs against the table inside
    /// that transaction and answers the outcome to record. `name` is the
    /// operation's recorded name (`table:Entry.add`).
    pub(crate) async fn job_write_with_its_record<'t, F, Fut>(
        &self,
        job: &DurableJobContext,
        table: &TableRef<'t>,
        name: &str,
        label: &str,
        write: F,
    ) -> Result<J, RuntimeError>
    where
        F: FnOnce(WriteTarget<'t>) -> Fut,
        Fut: std::future::Future<Output = Result<J, RuntimeError>>,
    {
        let transaction = std::sync::Arc::new(self.begin_unrecorded(table.database, table.location, table.engine).await?);
        let written = async {
            let outcome = write(WriteTarget { table: *table, transaction: Some(transaction.clone()) }).await?;
            let inside = TableRef { transaction: Some(&transaction), ..*table };
            self.job_record_write(job, &inside, label, &outcome).await?;
            Ok::<_, RuntimeError>(outcome)
        }
        .await;
        let transaction = std::sync::Arc::try_unwrap(transaction)
            .map_err(|_| RuntimeError::Other(format!("the transaction of a job's write to `{}` is still in use when it ends", table.name)))?;
        match written {
            Ok(outcome) => {
                // Other processes on Postgres are told of the row with the
                // commit; this process's subscribers by the caller.
                if let Some(after) = super::recorded::revision_after(name, &outcome) {
                    transaction.written.note(table.name, table.row_key.map(|key| (key, after)));
                }
                self.commit_unrecorded(transaction).await?;
                Ok(outcome)
            }
            Err(error) => {
                // The write's own failure is the one to report.
                let _ = self.rollback_unrecorded(transaction).await;
                Err(error)
            }
        }
    }
}

/// The table a write addresses: the table as its caller gave it, or the
/// same table inside the transaction a durable job's write runs in.
pub(crate) struct WriteTarget<'t> {
    table: TableRef<'t>,
    transaction: Option<std::sync::Arc<TableTransaction>>,
}

impl<'t> WriteTarget<'t> {
    /// `table` as it is.
    pub(crate) fn of(table: &TableRef<'t>) -> Self {
        Self { table: *table, transaction: None }
    }

    pub(crate) fn target(&self) -> TableRef<'_> {
        match &self.transaction {
            Some(transaction) => TableRef { transaction: Some(transaction), ..self.table },
            None => self.table,
        }
    }
}

fn unreadable(table: &TableRef<'_>, why: &str) -> RuntimeError {
    RuntimeError::Other(format!("the record of the job's writes in database `{}` (table `{JOB_RECORD_TABLE}`) is unreadable: {why}", table.database))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names a database already holds. A change here would leave a job
    /// begun before it writing its rows again.
    #[test]
    fn the_record_table_keeps_its_name_and_columns() {
        assert_eq!(
            create_job_record_table_sql(),
            "CREATE TABLE IF NOT EXISTS \"corvid_job_writes\" (\n    \"job\" TEXT NOT NULL,\n    \"label\" TEXT NOT NULL,\n    \"outcome\" TEXT NOT NULL,\n    PRIMARY KEY (\"job\", \"label\")\n);"
        );
    }
}
