//! A built program's table operations (docs/proposals/tables-in-native-code.md).
//!
//! The interpreter turns a record into a row and runs the operation through
//! [`Runtime`]'s table functions. A built program does the same through
//! these entry points: it registers its declared tables once, at start, and
//! then calls an operation by the table's number with its arguments as
//! public-JSON texts. The row crosses as the same public JSON the
//! interpreter's conversion reads (`tables::row_from_json`,
//! `tables::json_from_row`), and the answer is decoded into the
//! operation's result type exactly as a tool's answer is
//! ([`super::typed_json::decode_answer`]). So a row reads the same on both
//! tiers, and each operation is recorded and replayed under the same name,
//! `table:<Table>.<op>`.
//!
//! Built so far: registration, `get`, the four writes, a query's rows
//! (`where`, `order_by`, `take`) and its aggregate stage, answered by the
//! runtime's one implementation ([`Runtime::answer_aggregate`]).
//! A query's condition crosses as a [`DeclaredQuery`] the compiler wrote,
//! filled by the runtime's one builder, as the interpreter's is.
//!
//! A write does what the interpreter's does around it, through the same
//! runtime code: the commit names the row by its live key
//! ([`DeclaredTable::live_key`]), and a reversible run records the change
//! ([`DeclaredTable::record_write`]). The field rules of `add`'s values
//! are held by the caller on each tier, before the call, as they are for
//! every other refined value. A table's number is its place in
//! the array the program registers; the code generator decides the order.
//!
//! A table the code generator should never have handed over (a sealed
//! column, an embedding, a grounded table's `get`) is refused here too, as
//! an internal compiler error: the compiler refuses such a program by name
//! (`native_ability.rs`), and this is the second line, so the two cannot
//! disagree in silence.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;
use std::sync::{Arc, RwLock};

use serde_json::Value as J;

use crate::abi::CorvidString;
use crate::db::DbValue;
use crate::errors::RuntimeError;
use crate::change_log::ChangeKind;
use crate::tables::{
    column_from_json, compared_value, key_columns, refuse_too_many_values, bridged_json_from_row, bridged_row_from_json, AggregateAnswer, RowBridge, AggregateFailure, ColumnKind,
    DeclaredDatabase, DeclaredQuery, DeclaredTable, QueryOperands, TableTransaction, WriteConflict,
};
use crate::Runtime;

/// The tables a built program declared, by number: the index is the
/// number the code generator gives a table (`ir.tables` order).
static TABLES: RwLock<Option<Arc<Vec<Arc<DeclaredTable>>>>> = RwLock::new(None);

/// Why a declared table cannot be used by a built program, or `None`.
///
/// The rule is `corvid_ir::table_not_native`, which the compiler asks
/// before it builds, reading the record's types. A built program carries
/// no types, so this second line sees only what a [`DeclaredTable`] shows:
/// a grounded table. A `Grounded` value inside a column is stored as JSON
/// and is the compiler's alone to see.
fn not_native(table: &DeclaredTable) -> Option<String> {
    table.grounded.then(|| "it is a grounded table".to_string())
}

/// The declared tables, read from the JSON the compiler wrote, refusing a
/// table a built program cannot use.
fn read_tables(json: &str) -> Vec<Arc<DeclaredTable>> {
    let tables: Vec<DeclaredTable> = serde_json::from_str(json)
        .unwrap_or_else(|err| panic!("internal compiler error: a built program's tables do not read back: {err}"));
    tables
        .into_iter()
        .map(|table| {
            if let Some(why) = not_native(&table) {
                panic!("internal compiler error: table `{}` reached a built program, and {why}, which native code does not run yet", table.name);
            }
            Arc::new(table)
        })
        .collect()
}

/// The table with number `table`. A number no table has, or a call before
/// the program registered its tables, is the compiler's fault.
fn table_numbered(table: i64) -> Arc<DeclaredTable> {
    let tables = TABLES.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(tables) = tables.as_ref() else {
        panic!("internal compiler error: a table operation ran before the program registered its tables");
    };
    usize::try_from(table)
        .ok()
        .and_then(|index| tables.get(index))
        .cloned()
        .unwrap_or_else(|| panic!("internal compiler error: no table has the number {table}; {} are registered", tables.len()))
}

/// The database named `name` that a registered table lives in, for an
/// `atomic:` block to begin a transaction on.
pub(super) fn database_named(name: &str) -> Option<DeclaredDatabase> {
    let tables = TABLES.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    tables.as_ref()?.iter().find(|table| table.database.name == name).map(|table| table.database.clone())
}

/// `Book.get(key)` as public JSON: the row, or `null` for no row (an
/// `Option`'s public form). The operation is the runtime's own, so it is
/// recorded and replayed as the interpreter's is.
async fn answer_get(runtime: &Runtime, table: &DeclaredTable, transaction: Option<&TableTransaction>, key: &[J]) -> Result<J, RuntimeError> {
    let target = table.target(transaction).map_err(RuntimeError::Other)?;
    let bridge = RowBridge::for_table(runtime, table).map_err(RuntimeError::Other)?;
    bridge.check_models(runtime, &target).await?;
    let key = key_columns(table, key).map_err(RuntimeError::Other)?;
    match runtime.table_get(&target, key).await? {
        Some(row) => bridged_json_from_row(table, row, Some(&bridge)).map_err(RuntimeError::Other),
        None => Ok(J::Null),
    }
}

/// A built program's computed values for a query, as public JSON, each
/// stored as its column is, through the conversion a row's fields use.
struct JsonOperands(std::vec::IntoIter<J>);

impl JsonOperands {
    fn next(&mut self) -> Result<J, String> {
        self.0.next().ok_or_else(|| "a query condition is missing a value".to_string())
    }
}

/// A value compared with `column` of `table`: a `Float` against an `Int`
/// column stays a float, as on the interpreter.
fn compared_column(table: &DeclaredTable, column: &str, value: &J) -> Result<DbValue, String> {
    let at = table.columns.iter().position(|name| name == column).ok_or_else(|| format!("table `{}` has no column `{column}`", table.name))?;
    let kind = table.kinds[at];
    let float = value.as_f64().filter(|_| value.is_f64());
    compared_value(kind, float, || {
        column_from_json(kind, table.nullable[at], value).map_err(|problem| format!("column `{column}` of table `{}`: {problem}", table.name))
    })
}

impl QueryOperands for JsonOperands {
    fn value(&mut self, table: &DeclaredTable, column: &str) -> Result<DbValue, String> {
        let value = self.next()?;
        compared_column(table, column, &value)
    }

    fn list(&mut self, table: &DeclaredTable, column: &str) -> Result<Vec<DbValue>, String> {
        let J::Array(items) = self.next()? else {
            return Err(format!("`contains` on column `{column}` needs a list"));
        };
        refuse_too_many_values(column, items.len())?;
        items.iter().map(|item| compared_column(table, column, item)).collect()
    }

    /// A `nearest` stage's vector, in the native tensor's JSON form.
    fn vector(&mut self) -> Result<Vec<f32>, String> {
        let json = self.next()?;
        match corvid_models::TensorValue::from_json(&json)?.data {
            corvid_models::TensorData::Float32(values) => Ok(values),
            _ => Err("`nearest` ranks against an embedding of 32-bit floats".to_string()),
        }
    }

    fn count(&mut self) -> Result<i64, String> {
        let value = self.next()?;
        value.as_i64().ok_or_else(|| format!("`take` needs an Int, got {value}"))
    }
}

/// `Book.where(...).order_by(...).take(n)` as public JSON: the rows, in
/// the query's order. The query is the runtime's own, so it is recorded
/// and replayed as the interpreter's is.
async fn answer_query(runtime: &Runtime, table: &DeclaredTable, transaction: Option<&TableTransaction>, query: &DeclaredQuery, operands: Vec<J>) -> Result<J, AggregateFailure> {
    let other = AggregateFailure::Other;
    let declared = query;
    let mut query = declared.query(table, &mut JsonOperands(operands.into_iter())).map_err(other)?;
    // A live evaluation that re-checks only the rows a commit wrote reads
    // only those, under the query's own condition, as on the interpreter.
    if let Some(keys) = super::live_runner_exports::rechecked_keys(&table.name) {
        let only = crate::tables::written_keys_filter(&table.name, &table.keys, keys, |column, part| compared_column(table, column, part)).map_err(other)?;
        query.filter = Some(match query.filter.take() {
            Some(condition) => crate::tables::TableFilter::And(Box::new(condition), Box::new(only)),
            None => only,
        });
    }
    let target = table.target(transaction).map_err(other)?;
    let bridge = RowBridge::for_table(runtime, table).map_err(other)?;
    bridge.check_models(runtime, &target).await?;
    // A `nearest` search, ranked by the runtime's one ranking, answers
    // each row as a `Ranked` in its public form.
    if query.nearest.is_some() {
        let ranked = runtime.answer_nearest(table, &target, query).await?;
        return ranked
            .into_iter()
            .map(|(row, score)| Ok(serde_json::json!({ "item": bridged_json_from_row(table, row, Some(&bridge))?, "score": score })))
            .collect::<Result<Vec<_>, String>>()
            .map(J::Array)
            .map_err(other);
    }
    let Some(aggregate) = &declared.aggregate else {
        let rows = runtime.table_query(&target, &query).await?;
        return rows.into_iter().map(|row| bridged_json_from_row(table, row, Some(&bridge))).collect::<Result<Vec<_>, _>>().map(J::Array).map_err(other);
    };
    // An aggregate reads the rows the condition keeps, as on the
    // interpreter; the answer is the stage's type in its public form.
    Ok(match runtime.answer_aggregate(table, &target, query.filter, aggregate).await? {
        AggregateAnswer::Value(json) => json,
        AggregateAnswer::Entries(entries) => J::Array(entries.into_iter().map(|(key, value)| J::Array(vec![key, value])).collect()),
        AggregateAnswer::Rows(rows) => {
            let key = aggregate.column.as_deref().ok_or_else(|| other(format!("`{}` names no column", aggregate.op.name())))?;
            let mut entries = Vec::with_capacity(rows.len());
            for row in rows {
                let row = bridged_json_from_row(table, row, Some(&bridge)).map_err(other)?;
                let held = row.get(key).cloned().ok_or_else(|| other(format!("a `{}` row has no `{key}`", table.name)))?;
                entries.push(J::Array(vec![held, row]));
            }
            J::Array(entries)
        }
    })
}

/// The four writes, as the code generator names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// A `Conflict<Row>` as public JSON: the case, and the row it carries if
/// any (`corvid_public_json::conflict_decl`).
fn conflict_json(table: &DeclaredTable, conflict: WriteConflict, bridge: Option<&RowBridge>) -> Result<J, String> {
    let case = conflict.case().name();
    let fields = match conflict.into_row() {
        Some(row) => vec![bridged_json_from_row(table, row, bridge)?],
        None => Vec::new(),
    };
    Ok(serde_json::json!({ "tag": "variant", "type": "Conflict", "variant": case, "fields": fields }))
}

/// A write's answer as public JSON, of the type the checker gives it:
/// `Result<Row, Conflict<Row>>`, except `add` on a table that declares no
/// `unique` rule, which nothing can refuse, and answers the row.
fn write_answer(table: &DeclaredTable, write: Write, outcome: Result<J, WriteConflict>, bridge: Option<&RowBridge>) -> Result<J, String> {
    let refusable = write != Write::Add || !table.unique.is_empty();
    match outcome {
        Ok(row) if !refusable => Ok(row),
        Ok(row) => Ok(serde_json::json!({ "tag": "ok", "ok": row })),
        Err(conflict) if refusable => Ok(serde_json::json!({ "tag": "err", "err": conflict_json(table, conflict, bridge)? })),
        Err(_) => Err(format!("`{}.add` was refused, and the table declares nothing that could refuse it", table.name)),
    }
}

/// The values `add` stores: one public-JSON value per field of the row
/// without its numbered key and without `revision`, in declaration order.
fn added_values(table: &DeclaredTable, values: &[J], bridge: &RowBridge) -> Result<Vec<DbValue>, String> {
    let numbered = table.keys.first().ok_or_else(|| format!("table `{}` has no key", table.name))?;
    let given: Vec<usize> = (0..table.columns.len())
        .filter(|&at| table.columns[at] != *numbered && table.columns[at] != corvid_ast::TableDecl::REVISION_FIELD)
        .collect();
    if given.len() != values.len() {
        return Err(format!("`{}.add` takes {} values and was given {}", table.name, given.len(), values.len()));
    }
    given
        .iter()
        .zip(values)
        .map(|(&at, value)| {
            match (table.kinds[at], &bridge.embeddings) {
                (ColumnKind::Embedding { .. }, Some(embeddings)) => embeddings.store(at, table.kinds[at], table.nullable[at], value),
                (kind, _) => column_from_json(kind, table.nullable[at], value),
            }
                .map_err(|problem| format!("column `{}` of table `{}`: {problem}", table.columns[at], table.name))
        })
        .collect()
}

/// `Book.insert(row)`, `Book.add(...)`, `Book.save(row)`,
/// `Book.delete(row)` as public JSON, through the runtime's own writes.
async fn answer_write(runtime: &Runtime, table: &DeclaredTable, transaction: Option<&TableTransaction>, write: Write, args: &[J]) -> Result<J, RuntimeError> {
    let fail = RuntimeError::Other;
    // A built server's reversible action records into its run's log.
    let log = runtime.change_log().cloned().or_else(super::action_endpoint_exports::change_log);
    let bridge = RowBridge::for_table(runtime, table).map_err(fail)?;
    bridge.check_models(runtime, &table.target(transaction).map_err(fail)?).await?;
    let bridged = Some(&bridge);
    if write == Write::Add {
        let values = added_values(table, args, &bridge).map_err(fail)?;
        let target = table.target(transaction).map_err(fail)?;
        let outcome = match runtime.table_add(&target, values).await? {
            Ok(stored) => {
                let stored = bridged_json_from_row(table, stored, bridged).map_err(fail)?;
                if let Some(log) = &log {
                    table.record_write(log, ChangeKind::Inserted, None, &stored).map_err(fail)?;
                }
                Ok(stored)
            }
            Err(conflict) => Err(conflict),
        };
        return write_answer(table, write, outcome, bridged).map_err(fail);
    }
    let [given] = args else {
        return Err(fail(format!("`{}.{}` takes one row, and was given {}", table.name, write.name(), args.len())));
    };
    let row = bridged_row_from_json(table, given, bridged).map_err(fail)?;
    // How a live subscription names the row, so the commit names it.
    let key = table.live_key(given).map_err(fail)?;
    let target = table.target(transaction).map_err(fail)?;
    let target = crate::tables::TableRef { row_key: Some(&key), ..target };
    // A reversible run records the row as it was before a save.
    let before = match (&log, write) {
        (Some(_), Write::Save) => {
            let key_values: Vec<J> = table.keys.iter().map(|name| given.get(name).cloned().unwrap_or(J::Null)).collect();
            let columns = key_columns(table, &key_values).map_err(fail)?;
            runtime.table_get(&target, columns).await?.map(|row| bridged_json_from_row(table, row, bridged)).transpose().map_err(fail)?
        }
        _ => None,
    };
    let outcome = match write {
        Write::Insert => runtime.table_insert(&target, row).await?,
        Write::Save => runtime.table_save(&target, row).await?,
        _ => runtime.table_delete(&target, row).await?,
    };
    let outcome = match outcome {
        Ok(stored) => {
            let stored = bridged_json_from_row(table, stored, bridged).map_err(fail)?;
            if let Some(log) = &log {
                let (kind, before) = match write {
                    Write::Insert => (ChangeKind::Inserted, None),
                    Write::Save => (ChangeKind::Saved, before),
                    _ => (ChangeKind::Deleted, Some(stored.clone())),
                };
                table.record_write(log, kind, before, &stored).map_err(fail)?;
            }
            Ok(stored)
        }
        Err(conflict) => Err(conflict),
    };
    write_answer(table, write, outcome, bridged).map_err(fail)
}

/// A write called from native code: the arguments' texts, the runtime's
/// write, and the answer decoded into `plan`, as for [`corvid_table_get`].
///
/// # Safety
/// The `arg_count` strings at `args` must be live Corvid strings; `plan`,
/// `plan_len` and `typeinfos` as for `corvid_json_decode_typed`; `payload`
/// a writable, aligned slot.
#[allow(clippy::too_many_arguments)]
unsafe fn table_write(
    write: Write,
    table: i64,
    args: *const CorvidString,
    arg_count: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    payload: *mut i64,
) -> i64 {
    if super::outage::library_stop_held() {
        // SAFETY: `payload` is a writable, aligned slot, as this function's
        // `# Safety` requires.
        unsafe { payload.write(0) };
        return 0;
    }
    let declared = table_numbered(table);
    let call = format!("table:{}.{}", declared.name, write.name());
    let given: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            // SAFETY: `index` is below `arg_count`, and the `arg_count` strings at
            // `args` are live Corvid strings, as this function's `# Safety` requires;
            // each is borrowed only while it is parsed.
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| panic!("internal compiler error: native code encoded an argument of `{call}` that is not JSON: {err}"))
        })
        .collect();
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let task_runtime = runtime.clone();
    let task_table = declared.clone();
    // A write inside an `atomic:` block runs in the block's transaction.
    let transaction = super::atomic_exports::open_transaction();
    let answer = super::outage::within_deadline(&state.tokio_handle(), async move { answer_write(&task_runtime, &task_table, transaction.as_deref(), write, &given).await });
    let answer = match answer {
        Ok(answer) => answer,
        Err(err) => {
            super::stop_if_replay_failed(&format!("corvid: `{call}`"), &err);
            super::outage::fail_error(format!("corvid: `{call}`: {err}"), &err, &call);
            // SAFETY: `payload` is a writable, aligned slot, as this function's
            // `# Safety` requires.
            unsafe { payload.write(0) };
            return 0;
        }
    };
    // SAFETY: `plan`, `plan_len` and `typeinfos` are as for
    // `corvid_json_decode_typed`, as this function's `# Safety` requires,
    // which is all `decoded_or_stopped` asks.
    let bits = unsafe { decoded_or_stopped(&declared, &call, &answer, plan, plan_len, typeinfos) };
    // SAFETY: `payload` is a writable, aligned slot, as this function's
    // `# Safety` requires.
    unsafe { payload.write(bits) };
    0
}

/// `Book.insert(row)`: one text, the row's public JSON object. Answers
/// `Result<Book, Conflict<Book>>`.
///
/// # Safety
/// As for [`corvid_table_get`].
#[no_mangle]
pub unsafe extern "C" fn corvid_table_insert(table: i64, args: *const CorvidString, arg_count: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, payload: *mut i64) -> i64 {
    // SAFETY: this function's `# Safety` is `corvid_table_get`'s, the same
    // contract `table_write` asks of its arguments.
    unsafe { table_write(Write::Insert, table, args, arg_count, plan, plan_len, typeinfos, payload) }
}

/// `Card.add(...)`: one text per value, the row's fields without its
/// numbered key, in declaration order. Answers the row, or
/// `Result<Card, Conflict<Card>>` when the table declares a `unique` rule.
///
/// # Safety
/// As for [`corvid_table_get`].
#[no_mangle]
pub unsafe extern "C" fn corvid_table_add(table: i64, args: *const CorvidString, arg_count: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, payload: *mut i64) -> i64 {
    // SAFETY: this function's `# Safety` is `corvid_table_get`'s, the same
    // contract `table_write` asks of its arguments.
    unsafe { table_write(Write::Add, table, args, arg_count, plan, plan_len, typeinfos, payload) }
}

/// `Book.save(row)`: as [`corvid_table_insert`].
///
/// # Safety
/// As for [`corvid_table_get`].
#[no_mangle]
pub unsafe extern "C" fn corvid_table_save(table: i64, args: *const CorvidString, arg_count: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, payload: *mut i64) -> i64 {
    // SAFETY: this function's `# Safety` is `corvid_table_get`'s, the same
    // contract `table_write` asks of its arguments.
    unsafe { table_write(Write::Save, table, args, arg_count, plan, plan_len, typeinfos, payload) }
}

/// `Book.delete(row)`: as [`corvid_table_insert`].
///
/// # Safety
/// As for [`corvid_table_get`].
#[no_mangle]
pub unsafe extern "C" fn corvid_table_delete(table: i64, args: *const CorvidString, arg_count: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, payload: *mut i64) -> i64 {
    // SAFETY: this function's `# Safety` is `corvid_table_get`'s, the same
    // contract `table_write` asks of its arguments.
    unsafe { table_write(Write::Delete, table, args, arg_count, plan, plan_len, typeinfos, payload) }
}

/// Register the program's declared tables: a JSON array of
/// [`DeclaredTable`], in the order that gives each table its number.
///
/// # Safety
/// `tables` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_tables(tables: CorvidString) {
    // SAFETY: `tables` is a live Corvid string, as this function's `# Safety`
    // requires; it is borrowed only while the tables are read.
    let read = read_tables(unsafe { tables.as_str() });
    *TABLES.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(read));
}

/// `Book.get(key)`: the key's values as `arg_count` public-JSON texts, one
/// per key field in declaration order; the answer, an `Option` of the row,
/// decoded by `plan` and written to `payload` with one reference, the
/// caller's. A failure of the database is the run's to carry, as a failed
/// tool call is, and `payload` is zero.
///
/// # Safety
/// The `arg_count` strings at `args` must be live Corvid strings; `plan`,
/// `plan_len` and `typeinfos` as for `corvid_json_decode_typed`; `payload`
/// a writable, aligned slot.
#[no_mangle]
pub unsafe extern "C" fn corvid_table_get(
    table: i64,
    args: *const CorvidString,
    arg_count: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    payload: *mut i64,
) -> i64 {
    // A failure already held in this statement means the operation never runs.
    if super::outage::library_stop_held() {
        // SAFETY: `payload` is a writable, aligned slot, as this function's
        // `# Safety` requires.
        unsafe { payload.write(0) };
        return 0;
    }
    let declared = table_numbered(table);
    let call = format!("table:{}.get", declared.name);
    let key: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            // SAFETY: `index` is below `arg_count`, and the `arg_count` strings at
            // `args` are live Corvid strings, as this function's `# Safety` requires;
            // each is borrowed only while it is parsed.
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| panic!("internal compiler error: native code encoded a key of `{call}` that is not JSON: {err}"))
        })
        .collect();
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let task_runtime = runtime.clone();
    let task_table = declared.clone();
    let transaction = super::atomic_exports::open_transaction();
    let answer = super::outage::within_deadline(&state.tokio_handle(), async move { answer_get(&task_runtime, &task_table, transaction.as_deref(), &key).await });
    let answer = match answer {
        Ok(answer) => answer,
        Err(err) => {
            super::stop_if_replay_failed(&format!("corvid: `{call}`"), &err);
            super::outage::fail_error(format!("corvid: `{call}`: {err}"), &err, &call);
            // SAFETY: `payload` is a writable, aligned slot, as this function's
            // `# Safety` requires.
            unsafe { payload.write(0) };
            return 0;
        }
    };
    // SAFETY: `plan`, `plan_len` and `typeinfos` are as for
    // `corvid_json_decode_typed`, as this function's `# Safety` requires,
    // which is all `decoded_or_stopped` asks.
    let bits = unsafe { decoded_or_stopped(&declared, &call, &answer, plan, plan_len, typeinfos) };
    // SAFETY: `payload` is a writable, aligned slot, as this function's
    // `# Safety` requires.
    unsafe { payload.write(bits) };
    0
}

/// A query's rows: `query`, the [`DeclaredQuery`] the compiler wrote, and
/// its computed values as `arg_count` public-JSON texts, the condition's
/// in order and then `take`'s count. The answer, the list of rows, is
/// decoded by `plan` and written to `payload`, as for [`corvid_table_get`].
///
/// # Safety
/// `query` must be a live Corvid string; the rest as for
/// [`corvid_table_get`].
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn corvid_table_query(
    table: i64,
    query: CorvidString,
    args: *const CorvidString,
    arg_count: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    payload: *mut i64,
) -> i64 {
    if super::outage::library_stop_held() {
        // SAFETY: `payload` is a writable, aligned slot, as this function's
        // `# Safety` requires.
        unsafe { payload.write(0) };
        return 0;
    }
    let declared = table_numbered(table);
    let call = format!("table:{}.query", declared.name);
    // SAFETY: `query` is a live Corvid string, as this function's `# Safety`
    // requires; it is borrowed only while it is parsed.
    let query: DeclaredQuery = serde_json::from_str(unsafe { query.as_str() })
        .unwrap_or_else(|err| panic!("internal compiler error: the query of `{call}` does not read back: {err}"));
    let operands: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            // SAFETY: `index` is below `arg_count`, and the `arg_count` strings at
            // `args` are live Corvid strings, as this function's `# Safety` requires;
            // each is borrowed only while it is parsed.
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| panic!("internal compiler error: native code encoded a value of `{call}` that is not JSON: {err}"))
        })
        .collect();
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let task_runtime = runtime.clone();
    let task_table = declared.clone();
    let transaction = super::atomic_exports::open_transaction();
    // The deadline's own failure is the database's, as for every table call.
    let answer = super::outage::within_deadline(&state.tokio_handle(), async move {
        Ok(answer_query(&task_runtime, &task_table, transaction.as_deref(), &query, operands).await)
    })
    .unwrap_or_else(|err| Err(AggregateFailure::Database(err)));
    let answer = match answer {
        Ok(answer) => answer,
        // A database that fails is an outage, as for every table call.
        Err(AggregateFailure::Database(err)) => {
            super::stop_if_replay_failed(&format!("corvid: `{call}`"), &err);
            super::outage::fail_error(format!("corvid: `{call}`: {err}"), &err, &call);
            // SAFETY: `payload` is a writable, aligned slot, as this function's
            // `# Safety` requires.
            unsafe { payload.write(0) };
            return 0;
        }
        // A total past its type's range stops the run, as `+` does, with
        // the interpreter's words.
        Err(AggregateFailure::Arithmetic(message)) => {
            if !super::outage::hold_runtime_error(&message) {
                super::native_scalar::runtime_trap(&message);
            }
            // SAFETY: `payload` is a writable, aligned slot, as this function's
            // `# Safety` requires.
            unsafe { payload.write(0) };
            return 0;
        }
        Err(AggregateFailure::Other(message)) => {
            super::outage::fail(format!("corvid: `{call}`: {message}"), None);
            // SAFETY: `payload` is a writable, aligned slot, as this function's
            // `# Safety` requires.
            unsafe { payload.write(0) };
            return 0;
        }
    };
    // SAFETY: `plan`, `plan_len` and `typeinfos` are as for
    // `corvid_json_decode_typed`, as this function's `# Safety` requires,
    // which is all `decode_query_answer` asks.
    let decoded = unsafe { super::typed_json::decode_query_answer(&answer, plan, plan_len, typeinfos) };
    let bits = stopped_unless_decoded(&declared, &call, decoded);
    // SAFETY: `payload` is a writable, aligned slot, as this function's
    // `# Safety` requires.
    unsafe { payload.write(bits) };
    0
}

/// An operation's answer decoded into its type, or zero when the run was
/// stopped. A stored row that breaks its record's rule was written outside
/// the program: the run stops with the interpreter's sentence, and it is
/// not an outage, so no `try` catches it, as on the interpreter. Any other
/// failure to decode is the compiler's fault.
///
/// # Safety
/// As for [`super::typed_json::decode_answer`].
unsafe fn decoded_or_stopped(
    table: &DeclaredTable,
    call: &str,
    answer: &J,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> i64 {
    // SAFETY: `plan`, `plan_len` and `typeinfos` are as `decode_answer` asks,
    // as this function's `# Safety` requires.
    stopped_unless_decoded(table, call, unsafe { super::typed_json::decode_answer(answer, plan, plan_len, typeinfos) })
}

/// The decoded bits, or zero once the run is stopped, as for
/// [`decoded_or_stopped`].
fn stopped_unless_decoded(table: &DeclaredTable, call: &str, decoded: Result<i64, corvid_public_json::JsonDecodeError>) -> i64 {
    match decoded {
        Ok(bits) => bits,
        Err(err) => match stored_rule_broken(table, &err) {
            Some(sentence) => {
                super::outage::fail(format!("corvid: {sentence}"), None);
                0
            }
            None => panic!("internal compiler error: the answer of `{call}` does not decode as its type: {}", err.message()),
        },
    }
}

/// The sentence for a decode refused by a field's rule, or `None` for any
/// other failure, in the interpreter's words. The answer's path names the
/// column: a row's own, or one within a write's `ok` or a conflict's row.
/// A rule on the column itself breaks the row; a rule inside a column that
/// holds a record or a list is the column's value failing to decode, said
/// from that column, as the interpreter decodes each column on its own.
fn stored_rule_broken(table: &DeclaredTable, err: &corvid_public_json::JsonDecodeError) -> Option<String> {
    let rule = err.rule.as_deref()?;
    // Each key of the path with where it ends. What wraps a row (a list's
    // positions, `value`, `variant`, a conflict's fields) is named by the
    // answer's shape, so the first key that is a column is the row's.
    let mut keys = Vec::new();
    let mut start = 0;
    for (at, c) in err.path.char_indices().chain(std::iter::once((err.path.len(), '.'))) {
        if c == '.' || c == '[' {
            if at > start && !err.path[start..at].ends_with(']') {
                keys.push((&err.path[start..at], at));
            }
            start = at + 1;
        }
    }
    // The path holds a field's name in the JSON; the sentence says the
    // column's, as the interpreter's does.
    let column_of = |key: &str| table.columns.iter().find(|column| table.json_name(column) == key);
    if let Some((column, end)) = keys.iter().find_map(|&(key, end)| Some((column_of(key)?, end))) {
        let within = err.path[end..].trim_start_matches('.');
        if !within.is_empty() {
            let mut inside = err.clone();
            inside.path = within.to_string();
            return Some(format!("column `{column}` of table `{}`: {}", table.name, inside.message()));
        }
    }
    let field = err.path.rsplit('.').next().unwrap_or(&err.path);
    let field = field.split('[').next().unwrap_or(field);
    let field = column_of(field).map_or(field, String::as_str);
    // A calc rule the decoder could not run: shown as the interpreter
    // shows a stored value no rule has checked.
    let shown = if err.expected == corvid_public_json::calc_rule_expected(rule) {
        corvid_public_json::calc_rule_unchecked(&err.found, rule)
    } else {
        err.found.clone()
    };
    Some(crate::tables::stored_row_breaks_its_rule(&table.name, field, rule, &shown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::DeclaredDatabase;
    use corvid_ast::DatabaseLocation;

    fn book(path: &str) -> DeclaredTable {
        DeclaredTable {
            name: "Book".into(),
            keys: vec!["isbn".into()],
            columns: vec!["isbn".into(), "title".into(), "copies".into(), "note".into(), "revision".into()],
            kinds: vec![ColumnKind::Text, ColumnKind::Text, ColumnKind::Integer, ColumnKind::Text, ColumnKind::Integer],
            nullable: vec![false, false, false, true, false],
            unique: Vec::new(),
            grounded: false,
            embedding_models: Vec::new(),
            json_names: Default::default(),
            database: DeclaredDatabase {
                name: "shelf".into(),
                engine: "sqlite".into(),
                location: DatabaseLocation::Path(path.into()),
                tls: None,
                connections: None,
                encryption_key_secret: None,
                encryption_previous_secret: None,
            },
        }
    }

    /// A shelf with one book stored, in a file of its own.
    fn shelf() -> (tempfile::TempDir, DeclaredTable) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shelf.sqlite");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE \"Book\" (isbn TEXT PRIMARY KEY, title TEXT NOT NULL, copies INTEGER NOT NULL, note TEXT, revision INTEGER NOT NULL);
             INSERT INTO \"Book\" VALUES ('978-1', 'Dune', 3, NULL, 1);",
        )
        .unwrap();
        (dir, book(path.to_str().unwrap()))
    }

    /// The row a built program is answered is the row the interpreter's
    /// conversion makes, in the record's public form; no row is `null`.
    #[tokio::test]
    async fn get_answers_the_rows_public_json_or_null() {
        let (_dir, table) = shelf();
        let runtime = Runtime::builder().build();
        let found = answer_get(&runtime, &table, None, &[serde_json::json!("978-1")]).await.unwrap();
        assert_eq!(found, serde_json::json!({ "isbn": "978-1", "title": "Dune", "copies": 3, "note": null, "revision": 1 }));
        let missing = answer_get(&runtime, &table, None, &[serde_json::json!("978-9")]).await.unwrap();
        assert_eq!(missing, J::Null);
    }

    /// A write inside an open `atomic:` block runs in its transaction, and
    /// a run that ends with the block still open keeps none of it: the
    /// block is taken from the thread, named, and rolled back.
    #[tokio::test]
    async fn a_block_left_open_when_the_run_ends_keeps_nothing() {
        let (_dir, table) = shelf();
        let runtime = Runtime::builder().build();
        let engine = crate::tables::TableEngine::Sqlite;
        let transaction = runtime.table_begin(&table.database.name, &table.database.location, engine).await.unwrap();
        super::super::atomic_exports::hold_open(transaction);
        let open = super::super::atomic_exports::open_transaction();
        let row = serde_json::json!({ "isbn": "978-2", "title": "Emma", "copies": 1, "note": null, "revision": 0 });
        let written = answer_write(&runtime, &table, open.as_deref(), Write::Insert, &[row]).await.unwrap();
        assert_eq!(written["tag"], "ok", "{written}");
        drop(open);
        let left = super::super::atomic_exports::take_left_open().expect("the block was left open");
        assert!(super::super::atomic_exports::open_transaction().is_none(), "the thread holds no block now");
        runtime.table_rollback(left).await.unwrap();
        let read = answer_get(&runtime, &table, None, &[serde_json::json!("978-2")]).await.unwrap();
        assert_eq!(read, J::Null, "the write inside the block was not kept");
    }

    #[tokio::test]
    async fn a_key_of_the_wrong_shape_is_refused_by_name() {
        let (_dir, table) = shelf();
        let runtime = Runtime::builder().build();
        let none = answer_get(&runtime, &table, None, &[]).await.unwrap_err().to_string();
        assert!(none.contains("`Book.get` takes 1 key values, and was given 0"), "{none}");
        // A number where the key is text: refused, never stored or looked up as something else.
        assert!(answer_get(&runtime, &table, None, &[serde_json::json!(7)]).await.is_err());
    }

    /// The tables read back as the compiler wrote them, in order; a table
    /// native code does not run is refused loudly, not stored.
    #[test]
    fn registration_reads_the_tables_in_order_and_refuses_what_native_code_does_not_run() {
        let (_dir, first) = shelf();
        let mut second = first.clone();
        second.name = "Shelf".into();
        let written = serde_json::to_string(&vec![first.clone(), second.clone()]).unwrap();
        let read = read_tables(&written);
        assert_eq!((read[0].as_ref(), read[1].as_ref()), (&first, &second));

        let mut sealed = first.clone();
        sealed.kinds[3] = ColumnKind::Sealed;
        assert_eq!(not_native(&sealed), None, "a sealed column is sealed and opened natively");
        let mut embedded = first;
        embedded.kinds[3] = ColumnKind::Embedding { dimension: 3 };
        assert_eq!(not_native(&embedded), None, "an embedding column is stored and read natively");
        let mut grounded = shelf().1;
        grounded.grounded = true;
        assert!(not_native(&grounded).is_some_and(|why| why.contains("grounded table")));
        let refused = std::panic::catch_unwind(|| read_tables(&serde_json::to_string(&vec![grounded.clone()]).unwrap()));
        assert!(refused.is_err(), "a grounded table is never registered");
    }

    /// A query's rows are the interpreter's: the condition filled from the
    /// values in order, a float against an `Int` column compared as a
    /// number, the order and the count kept.
    #[tokio::test]
    async fn a_query_answers_its_rows_in_order() {
        use crate::tables::DeclaredFilter;
        use corvid_types::table_ops::QueryCompare;
        let (_dir, table) = shelf();
        let runtime = Runtime::builder().build();
        for (isbn, title, copies) in [("978-2", "Emma", 1), ("978-3", "Ulysses", 7)] {
            let row = serde_json::json!({ "isbn": isbn, "title": title, "copies": copies, "note": null, "revision": 0 });
            answer_write(&runtime, &table, None, Write::Insert, &[row]).await.unwrap();
        }
        let query = DeclaredQuery {
            filter: Some(DeclaredFilter::Compare { column: "copies".into(), op: QueryCompare::Lt }),
            order: Some("title".into()),
            descending: true,
            take: true,
            aggregate: None,
            nearest: None,
        };
        let rows = answer_query(&runtime, &table, None, &query, vec![serde_json::json!(3.5), serde_json::json!(5)]).await.unwrap();
        let titles: Vec<&str> = rows.as_array().unwrap().iter().map(|row| row["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Emma", "Dune"]);
        let limited = answer_query(&runtime, &table, None, &query, vec![serde_json::json!(3.5), serde_json::json!(1)]).await.unwrap();
        assert_eq!(limited.as_array().map(Vec::len), Some(1));
        let short = answer_query(&runtime, &table, None, &query, vec![serde_json::json!(3.5)]).await.unwrap_err();
        assert!(matches!(&short, AggregateFailure::Other(message) if message.contains("missing a value")), "{short:?}");
    }

    /// A table that numbers its rows, for `add`.
    fn notes() -> (tempfile::TempDir, DeclaredTable) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.sqlite");
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE \"Note\" (id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, revision INTEGER NOT NULL);")
            .unwrap();
        let mut table = book(path.to_str().unwrap());
        table.name = "Note".into();
        table.keys = vec!["id".into()];
        table.columns = vec!["id".into(), "text".into(), "revision".into()];
        table.kinds = vec![ColumnKind::Integer, ColumnKind::Text, ColumnKind::Integer];
        table.nullable = vec![false, false, false];
        (dir, table)
    }

    /// Each write answers the type the checker gives it, with its
    /// conflicts in their public form.
    #[tokio::test]
    async fn each_write_answers_its_result_and_its_conflicts() {
        let (_dir, table) = shelf();
        let runtime = Runtime::builder().build();
        let new = serde_json::json!({ "isbn": "978-2", "title": "Emma", "copies": 1, "note": null, "revision": 0 });
        let inserted = answer_write(&runtime, &table, None, Write::Insert, &[new.clone()]).await.unwrap();
        assert_eq!(inserted["tag"], "ok", "{inserted}");
        assert_eq!(inserted["ok"]["revision"], 1, "{inserted}");
        // The same key again is taken by the row that holds it.
        let taken = answer_write(&runtime, &table, None, Write::Insert, &[new]).await.unwrap();
        assert_eq!((taken["tag"].as_str(), taken["err"]["variant"].as_str()), (Some("err"), Some("Taken")), "{taken}");
        assert_eq!(taken["err"]["fields"][0]["title"], "Emma", "{taken}");

        // A save from the row as read moves its revision on; a save from a
        // stale copy is told the row changed, with the row stored now.
        let read = inserted["ok"].clone();
        let mut edited = read.clone();
        edited["copies"] = serde_json::json!(2);
        let saved = answer_write(&runtime, &table, None, Write::Save, &[edited]).await.unwrap();
        assert_eq!((saved["tag"].as_str(), saved["ok"]["revision"].as_i64()), (Some("ok"), Some(2)), "{saved}");
        let stale = answer_write(&runtime, &table, None, Write::Save, &[read.clone()]).await.unwrap();
        assert_eq!(stale["err"]["variant"], "Changed", "{stale}");
        assert_eq!(stale["err"]["fields"][0]["copies"], 2, "{stale}");

        let deleted = answer_write(&runtime, &table, None, Write::Delete, &[saved["ok"].clone()]).await.unwrap();
        assert_eq!(deleted["tag"], "ok", "{deleted}");
        let gone = answer_write(&runtime, &table, None, Write::Delete, &[saved["ok"].clone()]).await.unwrap();
        assert_eq!((gone["err"]["variant"].as_str(), gone["err"]["fields"].as_array().map(Vec::len)), (Some("Deleted"), Some(0)), "{gone}");
    }

    /// `add` on a table with no `unique` rule answers the row, numbered.
    #[tokio::test]
    async fn add_answers_the_numbered_row() {
        let (_dir, table) = notes();
        let runtime = Runtime::builder().build();
        let first = answer_write(&runtime, &table, None, Write::Add, &[serde_json::json!("milk")]).await.unwrap();
        let second = answer_write(&runtime, &table, None, Write::Add, &[serde_json::json!("eggs")]).await.unwrap();
        assert_eq!(first, serde_json::json!({ "id": 1, "text": "milk", "revision": 1 }));
        assert_eq!(second["id"], 2, "{second}");
        let wrong = answer_write(&runtime, &table, None, Write::Add, &[]).await.unwrap_err().to_string();
        assert!(wrong.contains("`Note.add` takes 1 values and was given 0"), "{wrong}");
    }

    /// A reversible run records each write as the interpreter's does: the
    /// row's key, what it was before, and the revision it reached.
    #[tokio::test]
    async fn a_reversible_runs_writes_are_recorded() {
        let (_dir, table) = shelf();
        let log = Arc::new(crate::change_log::ChangeLog::default());
        let runtime = Runtime::builder().build().with_change_log(log.clone());
        let row = serde_json::json!({ "isbn": "978-3", "title": "Ulysses", "copies": 1, "note": null, "revision": 0 });
        let inserted = answer_write(&runtime, &table, None, Write::Insert, &[row]).await.unwrap();
        let mut edited = inserted["ok"].clone();
        edited["copies"] = serde_json::json!(5);
        answer_write(&runtime, &table, None, Write::Save, &[edited]).await.unwrap();
        let changes = log.changes();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!((changes[0].kind, changes[0].before.is_none(), changes[0].after), (ChangeKind::Inserted, true, 1));
        assert_eq!(changes[0].key, serde_json::json!(["978-3"]));
        assert_eq!((changes[1].kind, changes[1].after), (ChangeKind::Saved, 2));
        assert_eq!(changes[1].before.as_ref().map(|row| row["copies"].clone()), Some(serde_json::json!(1)));
    }

    /// A rule inside a column that holds a record is that column's value
    /// failing to decode, said from the column as the interpreter says it,
    /// wherever the row sits in the answer.
    #[test]
    fn a_rule_inside_a_column_is_named_from_that_column() {
        let (_dir, table) = shelf();
        let expected = corvid_public_json::calc_rule_expected("valid_sku");
        for (path, within) in [("note.sku", "sku"), ("ok.note.sku", "sku"), ("[1].note.parts[0].sku", "parts[0].sku")] {
            let refused = corvid_public_json::JsonDecodeError::new(path, expected.clone(), "\"SKU-1\"").by_rule("valid_sku");
            assert_eq!(
                stored_rule_broken(&table, &refused),
                Some(format!("column `note` of table `Book`: at `{within}`: expected {expected}, found \"SKU-1\"")),
                "{path}"
            );
        }
    }

    /// A stored row that breaks its rule stops with the interpreter's
    /// sentence; any other decode failure is not taken for one.
    #[test]
    fn a_stored_row_breaking_its_rule_is_named_as_the_interpreter_names_it() {
        let (_dir, table) = shelf();
        let refused = corvid_public_json::JsonDecodeError::new("ok.copies", "a number between 0 and 10", "50").by_rule("between(0, 10)");
        assert_eq!(
            stored_rule_broken(&table, &refused).as_deref(),
            Some("a stored `Book` row breaks `Book.copies` must be between(0, 10): it holds 50")
        );
        // A calc rule the decoder could not run is shown as unchecked.
        let calc = corvid_public_json::JsonDecodeError::new("ok.copies", corvid_public_json::calc_rule_expected("stocked"), "50").by_rule("stocked");
        assert_eq!(
            stored_rule_broken(&table, &calc).as_deref(),
            Some("a stored `Book` row breaks `Book.copies` must be stocked: it holds 50, which the calc `stocked` has not checked here")
        );
        let shape = corvid_public_json::JsonDecodeError::new("copies", "Int", "a string");
        assert_eq!(stored_rule_broken(&table, &shape), None);
    }
}
