//! Recording what a reversible action changed, and undoing it (agent
//! activity AA-2).
//!
//! When a run carries a [`ChangeLog`], every table write the interpreter
//! makes is recorded there, through the runtime's one recording
//! (`DeclaredTable::record_write`), as a built program's writes are. Undo is
//! the runtime's too (`corvid_runtime::tables::undo_changes`): the
//! interpreter hands it the program's declared tables.
//!
//! A table with `Secret` or `Embedding` columns is never recorded: its rows'
//! public form hides the secret, or has no form for the vector, so it could
//! not be restored. A change to one leaves the log unrestorable, and the
//! activity entry says why (`DeclaredTable::why_undo_cannot_restore`).

use corvid_ir::{IrExprKind, IrFile, IrTable, IrType};
use corvid_runtime::change_log::{ChangeKind, ChangeLog, RowChange};
use corvid_runtime::db::DbValue;
use corvid_runtime::tables::{DeclaredTable, TableRef};
use corvid_types::Type;

pub use corvid_runtime::tables::UndoOutcome;

use super::Interpreter;
use crate::public_json::{decode_public_json, encode_public_json, UnknownFields};
use crate::value::Value;

/// Undo `changes`, the net changes a reversible run made, through
/// `runtime`, in one transaction: the runtime's undo, over the tables the
/// changes name, as the program declares them. `Err` is a failure to reach
/// or read the database, never a conflict.
pub async fn undo_changes(ir: &IrFile, runtime: &corvid_runtime::Runtime, changes: &[RowChange]) -> Result<UndoOutcome, String> {
    let mut tables: Vec<DeclaredTable> = Vec::new();
    for change in changes {
        if tables.iter().any(|table| table.name == change.table) {
            continue;
        }
        let table = table_named(ir, &change.table)?;
        let record = ir.types.iter().find(|ty| ty.id == table.def_id).ok_or_else(|| format!("table `{}` has no record type", table.name))?;
        tables.push(DeclaredTable::from_ir(&table, record));
    }
    corvid_runtime::tables::undo_changes(runtime, &tables, changes).await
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
        // Recorded by the runtime, as a built program's write is, from the
        // rows' public JSON, made only once the runtime knows undo can
        // restore the table: an embedding has no public JSON, and a write
        // to its table marks the log unrestorable, as a built program's does.
        let ty = Type::Struct(record.id);
        let declared = corvid_runtime::tables::DeclaredTable::from_ir(table, record);
        declared.record_write_with(log, kind, || {
            let before = before.map(|row| encode_public_json(row, &ty, &self.types_by_id)).transpose()?;
            let stored = encode_public_json(stored, &ty, &self.types_by_id)?;
            Ok((before, stored))
        })
    }

    /// The stored row with this key, read through `target`.
    pub(super) async fn row_by_key(&self, record: &IrType, table: &IrTable, target: &TableRef<'_>, key: &serde_json::Value) -> Result<Option<Value>, String> {
        let columns = self.key_columns(record, table, key)?;
        let row = self.runtime.table_get(target, columns).await.map_err(|e| e.to_string())?;
        row.map(|row| self.row_value(record, table, row)).transpose()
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
}
