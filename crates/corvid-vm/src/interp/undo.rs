//! Recording what a reversible action changed, and undoing it (agent
//! activity AA-2).
//!
//! When a run carries a [`ChangeLog`], every table write the interpreter
//! makes is recorded there: the row's key, the row as it was before (nothing
//! for an insert), and the revision the write left it at. Undo reads those
//! back in one transaction. It first checks that every row is still where the
//! change left it; if any row holds a newer revision, or a deleted row has
//! come back, nothing is restored and the current rows are answered as a
//! conflict, so a newer edit is never overwritten. Otherwise each row returns
//! to its state before the change.
//!
//! A table with `Secret` columns is never recorded: its rows' public form
//! hides the secret, so restoring from it would write the redaction over the
//! real value. A change to one leaves the log unrestorable.

use std::sync::Arc;

use corvid_ir::{IrExprKind, IrFile, IrTable, IrType};
use corvid_runtime::change_log::{ChangeKind, ChangeLog, RowChange};
use corvid_runtime::db::DbValue;
use corvid_runtime::tables::{TableEngine, TableRef, TableTransaction};
use corvid_types::Type;

use corvid_runtime::tables::DeclaredTable;
use super::Interpreter;
use crate::public_json::{decode_public_json, encode_public_json, UnknownFields};
use crate::value::Value;

/// How an undo ended.
#[derive(Debug, Clone, PartialEq)]
pub enum UndoOutcome {
    /// Every row is back to its state before the change.
    Undone,
    /// A newer edit exists; nothing was restored. The current row, in its
    /// public form, for each row that moved on (`null` for one that is gone).
    Conflict(Vec<serde_json::Value>),
}

/// Undo `changes`, the net changes a reversible run made, through
/// `runtime`, in one transaction. `Err` is a failure to reach or read the
/// database, never a conflict.
pub async fn undo_changes(ir: &IrFile, runtime: &corvid_runtime::Runtime, changes: &[RowChange]) -> Result<UndoOutcome, String> {
    let mut interpreter = Interpreter::new(ir, runtime);
    interpreter.undo(ir, changes).await
}

/// The table named `name`, wherever a body in `ir` reads or writes it.
fn table_named(ir: &IrFile, name: &str) -> Result<IrTable, String> {
    let mut found = None;
    corvid_ir::for_each_expr(ir, &mut |_, expr| {
        if found.is_none() {
            if let IrExprKind::TableOp { table, .. } | IrExprKind::TableQuery { table, .. } = &expr.kind {
                if table.name == name {
                    found = Some(table.clone());
                }
            }
        }
    });
    found.ok_or_else(|| format!("the program has no table `{name}`"))
}

impl<'ir> Interpreter<'ir> {
    /// Record a write the run made into its change log. `before` is the row
    /// as it was, `None` for an insert; `stored` is the row the write left,
    /// or for a delete, the row deleted.
    pub(super) fn record_change(
        &self,
        log: &ChangeLog,
        record: &IrType,
        table: &IrTable,
        kind: ChangeKind,
        before: Option<&Value>,
        stored: &Value,
    ) -> Result<(), String> {
        if record.fields.iter().any(|field| corvid_runtime::tables::is_sealed_column(&field.ty)) {
            log.mark_unrestorable(format!("table `{}` has `Secret` columns, which undo cannot restore", table.name));
            return Ok(());
        }
        let ty = Type::Struct(record.id);
        let after = self.revision_of(record, stored)?;
        log.record(RowChange {
            database: table.database.name.clone(),
            table: table.name.clone(),
            key: serde_json::from_str(&self.live_key(record, table, stored)?).map_err(|e| e.to_string())?,
            kind,
            before: before.map(|row| encode_public_json(row, &ty, &self.types_by_id)).transpose()?,
            after,
        });
        Ok(())
    }

    /// The stored row with this key, read through `target`.
    pub(super) async fn row_by_key(&self, record: &IrType, table: &IrTable, target: &TableRef<'_>, key: &serde_json::Value) -> Result<Option<Value>, String> {
        let columns = self.key_columns(record, table, key)?;
        let row = self.runtime.table_get(target, columns).await.map_err(|e| e.to_string())?;
        row.map(|row| self.row_value(record, table, row)).transpose()
    }

    async fn undo(&mut self, ir: &'ir IrFile, changes: &[RowChange]) -> Result<UndoOutcome, String> {
        let Some(first) = changes.first() else { return Ok(UndoOutcome::Undone) };
        if changes.iter().any(|change| change.database != first.database) {
            return Err("the change spans more than one database, which one transaction cannot undo".into());
        }
        let database = table_named(ir, &first.table)?.database;
        let engine = TableEngine::from_declaration(&database.engine, database.tls.as_deref(), database.connections)
            .ok_or_else(|| format!("database `{}` names engine `{}`, which the runtime does not run", database.name, database.engine))?;
        let transaction = Arc::new(self.runtime.table_begin(&database.name, &database.location, engine).await.map_err(|e| e.to_string())?);
        let outcome = self.undo_within(ir, changes, &transaction).await;
        let transaction = Arc::try_unwrap(transaction).map_err(|_| "the undo's transaction is still in use".to_string())?;
        match outcome {
            Ok(UndoOutcome::Undone) => {
                self.runtime.table_commit(transaction).await.map_err(|e| e.to_string())?;
                Ok(UndoOutcome::Undone)
            }
            other => {
                let _ = self.runtime.table_rollback(transaction).await;
                other
            }
        }
    }

    async fn undo_within(&mut self, ir: &'ir IrFile, changes: &[RowChange], transaction: &TableTransaction) -> Result<UndoOutcome, String> {
        // Check every row first: one that moved on stops the whole undo.
        let mut checked: Vec<(&RowChange, IrTable, Option<Value>)> = Vec::new();
        let mut conflicts = Vec::new();
        for change in changes.iter().rev() {
            let table = table_named(ir, &change.table)?;
            let record = *self.types_by_id.get(&table.def_id).ok_or_else(|| format!("table `{}` has no record type", table.name))?;
            let declared = DeclaredTable::from_ir(&table, record);
            let target = declared.target(Some(transaction))?;
            let row = self.row_by_key(record, &table, &target, &change.key).await?;
            let revision = row.as_ref().map(|row| self.revision_of(record, row)).transpose()?;
            let unchanged = match change.kind {
                ChangeKind::Inserted | ChangeKind::Saved => revision == Some(change.after),
                ChangeKind::Deleted => row.is_none(),
            };
            if !unchanged {
                conflicts.push(match &row {
                    Some(row) => encode_public_json(row, &Type::Struct(record.id), &self.types_by_id)?,
                    None => serde_json::Value::Null,
                });
            }
            checked.push((change, table, row));
        }
        if !conflicts.is_empty() {
            return Ok(UndoOutcome::Conflict(conflicts));
        }
        // Then restore each row, guarded by the revision just checked.
        for (change, table, row) in checked {
            let record = *self.types_by_id.get(&table.def_id).ok_or_else(|| format!("table `{}` has no record type", table.name))?;
            let ty = Type::Struct(record.id);
            let restore = match (change.kind, &change.before) {
                (ChangeKind::Inserted, _) => row.ok_or_else(|| "an inserted row was checked to exist".to_string())?,
                (_, Some(before)) => {
                    let mut before = before.clone();
                    if let Some(fields) = before.as_object_mut() {
                        fields.insert(corvid_ast::TableDecl::REVISION_FIELD.into(), serde_json::json!(change.after));
                    }
                    decode_public_json(&before, &ty, &self.types_by_id, UnknownFields::Reject).map_err(|e| e.to_string())?
                }
                (_, None) => return Err(format!("a change to table `{}` kept no prior row", table.name)),
            };
            let declared = DeclaredTable::from_ir(&table, record);
            let key = self.live_key(record, &table, &restore)?;
            let target = TableRef { row_key: Some(&key), ..declared.target(Some(transaction))? };
            let written = self.value_row(record, &table, &restore)?;
            let outcome = match change.kind {
                ChangeKind::Inserted => self.runtime.table_delete(&target, written).await,
                ChangeKind::Saved => self.runtime.table_save(&target, written).await,
                ChangeKind::Deleted => self.runtime.table_insert(&target, written).await,
            };
            if let Err(conflict) = outcome.map_err(|e| e.to_string())? {
                // Another writer got in between the check and the write.
                let current = match conflict.into_row().map(|row| self.row_value(record, &table, row)).transpose()? {
                    Some(row) => encode_public_json(&row, &ty, &self.types_by_id)?,
                    None => serde_json::Value::Null,
                };
                return Ok(UndoOutcome::Conflict(vec![current]));
            }
        }
        Ok(UndoOutcome::Undone)
    }

    /// A row's key columns, from its key's public JSON.
    fn key_columns(&self, record: &IrType, table: &IrTable, key: &serde_json::Value) -> Result<Vec<DbValue>, String> {
        let values = key.as_array().ok_or_else(|| format!("a `{}` key is not a list", record.name))?;
        table
            .keys
            .iter()
            .zip(values)
            .map(|(name, json)| {
                let field = record.fields.iter().find(|f| f.name == *name).ok_or_else(|| format!("table `{}` has no key field `{name}`", table.name))?;
                let value = decode_public_json(json, &field.ty, &self.types_by_id, UnknownFields::Reject).map_err(|e| e.to_string())?;
                self.to_column(&value, &field.ty)
            })
            .collect()
    }

    fn revision_of(&self, record: &IrType, row: &Value) -> Result<i64, String> {
        match row {
            Value::Struct(fields) => match fields.get_field(corvid_ast::TableDecl::REVISION_FIELD) {
                Some(Value::Int(revision)) => Ok(revision),
                _ => Err(format!("a `{}` row has no revision", record.name)),
            },
            _ => Err(format!("a `{}` row is not a record", record.name)),
        }
    }
}
