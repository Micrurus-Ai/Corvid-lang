//! `corvid migrate rekey` (encryption at rest K4b): seal every row still
//! under a database's `previous:` key again under its current key, so the
//! previous key can be retired.
//!
//! Each sealed value names its key in plain text, `corvid:v1:<key id>:`, so
//! the database itself finds the rows still under the previous key, a batch
//! at a time, whatever the table's key. Each row is opened and sealed again
//! through the same table bridge every read and write uses, then saved
//! under its revision: a row another writer changed meanwhile is a conflict
//! and is left alone, because that write already sealed it under the
//! current key. A run that stops part way leaves every row readable, and
//! running it again carries on.

use corvid_ir::{IrFile, IrTable};
use corvid_runtime::db::DbValue;
use corvid_runtime::tables::{TableFilter, TableQuery, WriteConflict};
use corvid_types::table_ops::QueryTextTest;

use corvid_runtime::tables::DeclaredTable;
use super::Interpreter;

/// What a rekey of one table found or did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RekeyOutcome {
    /// Its database declares no `previous:` key, so every row is already
    /// under the current one.
    NoPreviousKey,
    /// `--dry-run`: how many rows are still under the previous key.
    Pending(u64),
    /// Rows sealed again under the current key, and rows another writer
    /// saved while the rekey ran, which that write sealed under the current
    /// key itself.
    Done { sealed_again: u64, changed_meanwhile: u64 },
}

/// Rekey `table` of `ir` through `runtime`, `batch` rows at a time, or with
/// `dry_run` only count the rows still under the previous key.
pub async fn rekey_table(
    ir: &IrFile,
    runtime: &corvid_runtime::Runtime,
    table: &IrTable,
    batch: u32,
    dry_run: bool,
) -> Result<RekeyOutcome, String> {
    Interpreter::new(ir, runtime).rekey(table, batch.max(1), dry_run).await
}

impl<'ir> Interpreter<'ir> {
    async fn rekey(&mut self, table: &IrTable, batch: u32, dry_run: bool) -> Result<RekeyOutcome, String> {
        let Some(current) = &table.database.encryption_key_secret else {
            return Ok(RekeyOutcome::NoPreviousKey);
        };
        let Some(previous) = &table.database.encryption_previous_secret else {
            return Ok(RekeyOutcome::NoPreviousKey);
        };
        let ring = self.runtime.data_keyring(&table.database.name, current, Some(previous))?;
        let previous_id = ring.previous_id().ok_or("the keyring holds no previous key")?.to_string();
        let record = *self.types_by_id.get(&table.def_id).ok_or_else(|| format!("table `{}` has no record type", table.name))?;
        let declared = DeclaredTable::from_ir(table, record);
        let target = declared.target(None)?;
        let runtime_error = |e: corvid_runtime::RuntimeError| format!("table `{}`: {e}", table.name);

        // A row is still under the previous key when any of its sealed
        // columns starts with that key's mark.
        let mark = DbValue::Text(format!("corvid:v1:{previous_id}:"));
        let filter = record
            .fields
            .iter()
            .filter(|field| corvid_runtime::tables::is_sealed_column(&field.ty))
            .map(|field| TableFilter::Text { column: field.name.clone(), test: QueryTextTest::StartsWith, value: mark.clone() })
            .reduce(|left, right| TableFilter::Or(Box::new(left), Box::new(right)))
            .ok_or_else(|| format!("table `{}` has no `Secret` columns", table.name))?;

        if dry_run {
            let counted = self
                .runtime
                .table_aggregate(&target, Some(&filter), &corvid_runtime::tables::TableAggregate::Count)
                .await
                .map_err(runtime_error)?;
            let count = match counted.first().and_then(|row| row.first()) {
                Some(DbValue::Integer(n)) => u64::try_from(*n).unwrap_or(0),
                other => return Err(format!("table `{}`: a count came back as {other:?}", table.name)),
            };
            return Ok(RekeyOutcome::Pending(count));
        }

        let (mut sealed_again, mut changed_meanwhile) = (0u64, 0u64);
        let query = TableQuery { filter: Some(filter), order: None, descending: false, take: Some(i64::from(batch)), nearest: None };
        loop {
            let rows = self.runtime.table_query(&target, &query).await.map_err(runtime_error)?;
            if rows.is_empty() {
                break;
            }
            let mut progressed = false;
            for row in rows {
                // Opened with the keyring and sealed again under the current
                // key by the bridge every read and write goes through.
                let value = self.row_value(record, table, row)?;
                let resealed = self.value_row(record, table, &value)?;
                let key = self.live_key(record, table, &value)?;
                let target = corvid_runtime::tables::TableRef { row_key: Some(&key), ..target };
                match self.runtime.table_save(&target, resealed).await.map_err(runtime_error)? {
                    Ok(_) => {
                        sealed_again += 1;
                        progressed = true;
                    }
                    // Saved or deleted by another writer since this batch was
                    // read; a save sealed the row under the current key.
                    Err(WriteConflict::Changed(_) | WriteConflict::Deleted) => {
                        changed_meanwhile += 1;
                        progressed = true;
                    }
                    Err(WriteConflict::Taken(_)) => {
                        return Err(format!("table `{}`: saving row {key} again reported another row holding its key or a unique value", table.name));
                    }
                }
            }
            if !progressed {
                return Err(format!(
                    "table `{}`: a batch of rows under the previous key could not be saved and did not change; stopping rather than retrying them forever",
                    table.name
                ));
            }
        }
        Ok(RekeyOutcome::Done { sealed_again, changed_meanwhile })
    }
}
