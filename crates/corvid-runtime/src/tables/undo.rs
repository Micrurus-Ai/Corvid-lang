//! Undoing what a reversible action changed (agent activity AA-2), for
//! every server: `corvid serve` and a built server call this one
//! implementation.
//!
//! The changes are the net changes a run's [`ChangeLog`] recorded: each
//! row's key, the row as it was before (nothing for an insert), and the
//! revision the change left it at. Undo reads them back in one
//! transaction. It first checks that every row is still where the change
//! left it; if any row holds a newer revision, or a deleted row has come
//! back, nothing is restored and the current rows are answered as a
//! conflict, so a newer edit is never overwritten. Otherwise each row
//! returns to its state before the change.
//!
//! Rows are read and written as their record's public JSON through the
//! runtime's own table operations, as a built program's are
//! (`row_json`), so neither server needs the other's values.
//!
//! [`ChangeLog`]: crate::change_log::ChangeLog

use std::sync::Arc;

use serde_json::Value as J;

use super::{json_from_row, key_columns, row_from_json, DeclaredTable, TableEngine, TableRef, TableTransaction};
use crate::change_log::{ChangeKind, RowChange};
use crate::Runtime;

/// How an undo ended.
#[derive(Debug, Clone, PartialEq)]
pub enum UndoOutcome {
    /// Every row is back to its state before the change.
    Undone,
    /// A newer edit exists; nothing was restored. The current row, in its
    /// public form, for each row that moved on (`null` for one that is gone).
    Conflict(Vec<J>),
}

/// Undo `changes`, the net changes a reversible run made to rows of
/// `tables`, through `runtime`, in one transaction. `Err` is a failure to
/// reach or read the database, never a conflict.
pub async fn undo_changes(runtime: &Runtime, tables: &[DeclaredTable], changes: &[RowChange]) -> Result<UndoOutcome, String> {
    let Some(first) = changes.first() else { return Ok(UndoOutcome::Undone) };
    if changes.iter().any(|change| change.database != first.database) {
        return Err("the change spans more than one database, which one transaction cannot undo".into());
    }
    let database = &table_named(tables, &first.table)?.database;
    let engine = TableEngine::from_declaration(&database.engine, database.tls.as_deref(), database.connections)
        .ok_or_else(|| format!("database `{}` names engine `{}`, which the runtime does not run", database.name, database.engine))?;
    let transaction = Arc::new(runtime.table_begin(&database.name, &database.location, engine).await.map_err(|e| e.to_string())?);
    let outcome = undo_within(runtime, tables, changes, &transaction).await;
    let transaction = Arc::try_unwrap(transaction).map_err(|_| "the undo's transaction is still in use".to_string())?;
    match outcome {
        Ok(UndoOutcome::Undone) => {
            runtime.table_commit(transaction).await.map_err(|e| e.to_string())?;
            Ok(UndoOutcome::Undone)
        }
        other => {
            let _ = runtime.table_rollback(transaction).await;
            other
        }
    }
}

/// The table named `name` among the program's declared tables.
fn table_named<'t>(tables: &'t [DeclaredTable], name: &str) -> Result<&'t DeclaredTable, String> {
    tables.iter().find(|table| table.name == name).ok_or_else(|| format!("the program has no table `{name}`"))
}

/// The stored row with this key, as public JSON, read through `target`.
async fn row_by_key(runtime: &Runtime, table: &DeclaredTable, target: &TableRef<'_>, key: &J) -> Result<Option<J>, String> {
    let values = key.as_array().ok_or_else(|| format!("a `{}` key is not a list", table.name))?;
    let columns = key_columns(table, values)?;
    let row = runtime.table_get(target, columns).await.map_err(|e| e.to_string())?;
    row.map(|row| json_from_row(table, row)).transpose()
}

fn revision_of(table: &DeclaredTable, row: &J) -> Result<i64, String> {
    row.get(corvid_ast::TableDecl::REVISION_FIELD).and_then(J::as_i64).ok_or_else(|| format!("a `{}` row has no revision", table.name))
}

async fn undo_within(runtime: &Runtime, tables: &[DeclaredTable], changes: &[RowChange], transaction: &TableTransaction) -> Result<UndoOutcome, String> {
    // Check every row first: one that moved on stops the whole undo.
    let mut checked: Vec<(&RowChange, &DeclaredTable, Option<J>)> = Vec::new();
    let mut conflicts = Vec::new();
    for change in changes.iter().rev() {
        let table = table_named(tables, &change.table)?;
        let target = table.target(Some(transaction))?;
        let row = row_by_key(runtime, table, &target, &change.key).await?;
        let revision = row.as_ref().map(|row| revision_of(table, row)).transpose()?;
        let unchanged = match change.kind {
            ChangeKind::Inserted | ChangeKind::Saved => revision == Some(change.after),
            ChangeKind::Deleted => row.is_none(),
        };
        if !unchanged {
            conflicts.push(row.clone().unwrap_or(J::Null));
        }
        checked.push((change, table, row));
    }
    if !conflicts.is_empty() {
        return Ok(UndoOutcome::Conflict(conflicts));
    }
    // Then restore each row, guarded by the revision just checked.
    for (change, table, row) in checked {
        let restore = match (change.kind, &change.before) {
            (ChangeKind::Inserted, _) => row.ok_or_else(|| "an inserted row was checked to exist".to_string())?,
            (_, Some(before)) => {
                let mut before = before.clone();
                if let Some(fields) = before.as_object_mut() {
                    fields.insert(corvid_ast::TableDecl::REVISION_FIELD.into(), serde_json::json!(change.after));
                }
                before
            }
            (_, None) => return Err(format!("a change to table `{}` kept no prior row", table.name)),
        };
        let key = table.live_key(&restore)?;
        let target = TableRef { row_key: Some(&key), ..table.target(Some(transaction))? };
        let written = row_from_json(table, &restore)?;
        let outcome = match change.kind {
            ChangeKind::Inserted => runtime.table_delete(&target, written).await,
            ChangeKind::Saved => runtime.table_save(&target, written).await,
            ChangeKind::Deleted => runtime.table_insert(&target, written).await,
        };
        if let Err(conflict) = outcome.map_err(|e| e.to_string())? {
            // Another writer got in between the check and the write.
            let current = conflict.into_row().map(|row| json_from_row(table, row)).transpose()?.unwrap_or(J::Null);
            return Ok(UndoOutcome::Conflict(vec![current]));
        }
    }
    Ok(UndoOutcome::Undone)
}
