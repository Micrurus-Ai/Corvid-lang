//! Recorded table operations (B09 P1b): each runs live and is recorded
//! as a tool call named `table:<Table>.<op>`, or is served from the
//! replay trace without opening the database. The trace holds rows
//! and outcomes as JSON; the helpers here encode and decode them.

use super::{Row, TableRef, WriteConflict};
use crate::db::DbValue;
use crate::errors::RuntimeError;
use crate::Runtime;
use serde_json::Value as J;

/// The recorded and replayable operations (P1b). Each is recorded as a
/// tool call named `table:<Table>.<op>`; a replay serves the recorded
/// outcome and never opens the database.
impl Runtime {
    /// Every committed table write from now on, for live subscriptions
    /// (B14): a write outside an `atomic:` block once it succeeds, and a
    /// block's tables when it commits. A receiver that falls behind is
    /// told it lagged and should take a fresh snapshot.
    pub fn subscribe_table_commits(&self) -> tokio::sync::broadcast::Receiver<super::TableCommit> {
        self.table_commits.subscribe()
    }

    /// `told_by_the_database` is whether the database's engine tells other
    /// processes of the commit itself (Postgres), so it is not reported
    /// again ([`super::live::report_commits_with`]).
    pub(super) fn announce_commit(&self, database: &str, written: super::live::Written, told_by_the_database: bool) {
        if !written.tables.is_empty() {
            let commit = super::TableCommit { database: database.to_string(), tables: written.tables, rows: written.rows };
            super::live::report_commit(&commit, told_by_the_database);
            // No receiver is not an error: nobody is subscribed yet.
            let _ = self.table_commits.send(commit);
        }
    }

    /// A write that changed its table is announced now, or noted for its
    /// `atomic:` block's commit, with the row's key and the revision it
    /// reached (`after`) when the caller gave the key.
    fn wrote(&self, table: &TableRef<'_>, after: i64) {
        let row = table.row_key.map(|key| (key, after));
        match table.transaction {
            Some(transaction) => transaction.written.note(table.name, row),
            None => {
                let mut written = super::live::Written::default();
                written.note(table.name, row);
                self.announce_commit(table.database, written, table.engine.is_postgres());
            }
        }
    }

    /// `Shelf.get(key)`.
    pub async fn table_get(&self, table: &TableRef<'_>, key: Vec<DbValue>) -> Result<Option<Row>, RuntimeError> {
        let outcome = self
            .recorded_table_op(&call_name(table, "get"), key.iter().map(value_json).collect(), table, || async {
                Ok(match self.table_get_live(table, key).await? {
                    Some(row) => row_json(&row),
                    None => J::Null,
                })
            })
            .await?;
        if outcome.is_null() { Ok(None) } else { json_row(&outcome).map(Some) }
    }

    /// `Shelf.insert(row)`: `Ok` with the stored row (revision 1), or
    /// `Taken` with the row that holds its key or a `unique` value.
    pub async fn table_insert(&self, table: &TableRef<'_>, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let outcome = self.table_write(table, Write::Insert, row).await?;
        if let Ok(row) = &outcome {
            self.wrote(table, stored_revision(table, row));
        }
        Ok(outcome)
    }

    /// `Card.add(...)` on a numbered table: `values` are the row's columns
    /// without its key and without `revision`. `Ok` with the stored row,
    /// number included, or `Taken`. Recorded as `table:<Table>.add` with
    /// the values given and the row stored, so a replay returns the same
    /// number and opens no database.
    pub async fn table_add(&self, table: &TableRef<'_>, values: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let outcome = self.table_write(table, Write::Add, values).await?;
        if let Ok(row) = &outcome {
            // The row's key as live subscriptions name it: the key
            // fields' public JSON as a compact array, here one number.
            let key = table.columns.iter().position(|column| table.keys.first() == Some(column)).and_then(|at| match row.get(at) {
                Some(DbValue::Integer(number)) => Some(format!("[{number}]")),
                _ => None,
            });
            let named = TableRef { row_key: key.as_deref(), ..*table };
            self.wrote(&named, stored_revision(table, row));
        }
        Ok(outcome)
    }

    /// `Shelf.save(row)`: `Ok` with the stored row and its new revision,
    /// or the conflict that stopped it.
    pub async fn table_save(&self, table: &TableRef<'_>, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let outcome = self.table_write(table, Write::Save, row).await?;
        if let Ok(row) = &outcome {
            self.wrote(table, stored_revision(table, row));
        }
        Ok(outcome)
    }

    /// `Shelf.delete(row)`: `Ok` with the deleted row, or the conflict
    /// that stopped it.
    pub async fn table_delete(&self, table: &TableRef<'_>, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let outcome = self.table_write(table, Write::Delete, row).await?;
        if let Ok(row) = &outcome {
            self.wrote(table, stored_revision(table, row) + 1);
        }
        Ok(outcome)
    }

    /// One write, recorded as `table:<Table>.<op>` with the row given and
    /// its outcome. It is made against the target the record gives it:
    /// `table` itself, or, in a durable job, `table` inside the
    /// transaction the write shares with its record
    /// (`Runtime::recorded_table_write`).
    async fn table_write(&self, table: &TableRef<'_>, write: Write, row: Row) -> Result<Result<Row, WriteConflict>, RuntimeError> {
        let name = call_name(table, write.name());
        let named = name.clone();
        let outcome = self
            .recorded_table_write(&name, vec![row_json(&row)], table, |target| async move {
                let table = target.target();
                let outcome = match write {
                    Write::Insert => self.table_insert_live(&table, row).await?,
                    Write::Add => self.table_add_live(&table, row).await?,
                    Write::Save => self.table_save_live(&table, row).await?,
                    Write::Delete => self.table_delete_live(&table, row).await?,
                };
                let outcome = checked_write_json(outcome);
                if let Some(after) = revision_after(&named, &outcome) {
                    self.notify_other_processes(&table, after).await?;
                }
                Ok(outcome)
            })
            .await?;
        checked_write_outcome(table.name, write.name(), &outcome)
    }
}

/// The four writes, as their recorded names end.
#[derive(Debug, Clone, Copy)]
enum Write {
    Insert,
    Add,
    Save,
    Delete,
}

impl Write {
    fn name(self) -> &'static str {
        match self {
            Write::Insert => "insert",
            Write::Add => "add",
            Write::Save => "save",
            Write::Delete => "delete",
        }
    }
}

/// The revision a commit names for the row a write stored, from the
/// write's recorded name and outcome: the stored row's revision, and one
/// past it for the row a delete removed. `None` for a write that stored
/// nothing.
pub(super) fn revision_after(name: &str, outcome: &J) -> Option<i64> {
    let revision = outcome.get("ok")?.as_array()?.last()?.as_i64()?;
    Some(if name.ends_with(".delete") { revision + 1 } else { revision })
}

/// The revision of a row as stored (its last column), or 0 when the
/// row does not hold one, which a well-formed table never does.
fn stored_revision(table: &TableRef<'_>, row: &Row) -> i64 {
    debug_assert_eq!(row.len(), table.columns.len());
    match row.last() {
        Some(DbValue::Integer(revision)) => *revision,
        _ => 0,
    }
}

pub(super) fn call_name(table: &TableRef<'_>, op: &str) -> String {
    format!("table:{}.{op}", table.name)
}

fn malformed_outcome(table: &str, op: &str) -> RuntimeError {
    RuntimeError::Other(format!("the recorded outcome of `{table}.{op}` is malformed"))
}

/// A write's outcome in the trace: `{"ok": row}`, or `{"conflict":
/// "Changed" | "Deleted" | "Taken", "row": row}` naming the case, with
/// `row` absent for `Deleted`.
fn checked_write_json(outcome: Result<Row, WriteConflict>) -> J {
    match outcome {
        Ok(row) => serde_json::json!({ "ok": row_json(&row) }),
        Err(conflict) => {
            let mut recorded = serde_json::json!({ "conflict": conflict.case().name() });
            if let Some(row) = conflict.row() {
                recorded["row"] = row_json(row);
            }
            recorded
        }
    }
}

fn checked_write_outcome(table: &str, op: &str, outcome: &J) -> Result<Result<Row, WriteConflict>, RuntimeError> {
    if let Some(row) = outcome.get("ok") {
        return Ok(Ok(json_row(row)?));
    }
    if outcome.get("err").is_some() {
        // Recorded before writes named their conflict; which case it was
        // cannot be told from it, so it is not guessed.
        return Err(RuntimeError::Other(format!(
            "the recorded outcome of `{table}.{op}` predates named conflicts; record the trace again"
        )));
    }
    let case = outcome
        .get("conflict")
        .and_then(J::as_str)
        .and_then(corvid_types::ConflictCase::from_name)
        .ok_or_else(|| malformed_outcome(table, op))?;
    let row = outcome.get("row").map(json_row).transpose()?;
    WriteConflict::new(case, row).map(Err).ok_or_else(|| malformed_outcome(table, op))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each case is recorded by name and read back as itself.
    #[test]
    fn every_write_outcome_round_trips_through_the_trace() {
        let row = vec![DbValue::Integer(1), DbValue::Text("Novels".into()), DbValue::Integer(2)];
        for outcome in [
            Ok(row.clone()),
            Err(WriteConflict::Changed(row.clone())),
            Err(WriteConflict::Deleted),
            Err(WriteConflict::Taken(row.clone())),
        ] {
            let recorded = checked_write_json(outcome.clone());
            let read = checked_write_outcome("Shelf", "save", &recorded).expect("reads back");
            assert_eq!(read, outcome, "{recorded}");
        }
        assert_eq!(checked_write_json(Err(WriteConflict::Deleted)), serde_json::json!({ "conflict": "Deleted" }));
    }

    /// Each write's operation name is one a held request's record reads as
    /// a write, and a commit names the revision the row reached.
    #[test]
    fn every_write_is_named_as_a_record_reads_it() {
        let names: Vec<&str> = [Write::Insert, Write::Add, Write::Save, Write::Delete].iter().map(|write| write.name()).collect();
        assert_eq!(names, crate::held_record::TABLE_WRITES);
        let stored = serde_json::json!({ "ok": [1, "Novels", 2] });
        assert_eq!(revision_after("table:Shelf.save", &stored), Some(2));
        assert_eq!(revision_after("table:Shelf.delete", &stored), Some(3));
        assert_eq!(revision_after("table:Shelf.save", &serde_json::json!({ "conflict": "Deleted" })), None);
    }

    /// An outcome recorded before conflicts were named could be either
    /// case, so a replay refuses it instead of guessing.
    #[test]
    fn an_outcome_recorded_before_named_conflicts_is_refused() {
        let error = checked_write_outcome("Shelf", "save", &serde_json::json!({ "err": [1, "Novels", 2] })).unwrap_err();
        assert!(error.to_string().contains("predates named conflicts; record the trace again"), "{error}");
        let wrong = checked_write_outcome("Shelf", "save", &serde_json::json!({ "conflict": "Deleted", "row": [1] }));
        assert!(wrong.is_err(), "a Deleted conflict carries no row");
    }
}

/// A column value as JSON for the trace. An integer stays an integer
/// and a float keeps its decimal point, so the two read back apart.
pub(super) fn value_json(value: &DbValue) -> J {
    match value {
        DbValue::Null => J::Null,
        DbValue::Integer(n) => J::from(*n),
        DbValue::Float(f) => serde_json::Number::from_f64(*f).map(J::Number).unwrap_or(J::Null),
        DbValue::Text(text) => J::String(text.clone()),
        DbValue::Bool(b) => J::Bool(*b),
        DbValue::Bytes(bytes) => serde_json::json!({ RECORDED_BYTES: corvid_crypto::Bytes::new(bytes).to_base64_url() }),
    }
}

/// The key a recorded `Bytes` column value is held under.
const RECORDED_BYTES: &str = "bytes_base64url";

fn json_value(json: &J) -> Result<DbValue, RuntimeError> {
    Ok(match json {
        J::Null => DbValue::Null,
        J::Bool(b) => DbValue::Bool(*b),
        J::Number(n) => match n.as_i64() {
            Some(i) => DbValue::Integer(i),
            None => DbValue::Float(n.as_f64().unwrap_or_default()),
        },
        J::String(text) => DbValue::Text(text.clone()),
        J::Object(fields) if fields.len() == 1 && fields.contains_key(RECORDED_BYTES) => {
            let text = fields[RECORDED_BYTES].as_str().unwrap_or_default();
            let bytes = corvid_crypto::Bytes::from_base64_url(text)
                .map_err(|e| RuntimeError::Other(format!("a recorded `Bytes` column value is not base64url: {e}")))?;
            DbValue::Bytes(bytes.as_slice().to_vec())
        }
        other => return Err(RuntimeError::Other(format!("a recorded column value `{other}` is not a scalar"))),
    })
}

pub(super) fn row_json(row: &Row) -> J {
    J::Array(row.iter().map(value_json).collect())
}

pub(super) fn json_row(json: &J) -> Result<Row, RuntimeError> {
    json.as_array()
        .ok_or_else(|| RuntimeError::Other(format!("a recorded row `{json}` is not an array")))?
        .iter()
        .map(json_value)
        .collect()
}
