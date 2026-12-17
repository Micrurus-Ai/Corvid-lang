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
//! Built so far: registration and `get`. The writes, queries and
//! aggregates follow, in the same shape. A table's number is its place in
//! the array the program registers; the code generator decides the order.
//!
//! A table the code generator should never have handed over (a sealed
//! column, an embedding, a grounded table's `get`) is refused here too, as
//! an internal compiler error: the compiler refuses such a program by name
//! (`native_ability.rs`), and this is the second line, so the two cannot
//! disagree in silence.

use std::ffi::c_void;
use std::sync::{Arc, RwLock};

use serde_json::Value as J;

use crate::abi::CorvidString;
use crate::db::DbValue;
use crate::errors::RuntimeError;
use crate::tables::{column_from_json, json_from_row, ColumnKind, DeclaredTable};
use crate::Runtime;

/// The tables a built program declared, by number: the index is the
/// number the code generator gives a table (`ir.tables` order).
static TABLES: RwLock<Option<Arc<Vec<Arc<DeclaredTable>>>>> = RwLock::new(None);

/// Why a declared table cannot be used by a built program, or `None`.
///
/// The rule is `corvid_ir::table_not_native`, which the compiler asks
/// before it builds, reading the record's types. A built program carries
/// no types, so this second line sees only what a [`DeclaredTable`] shows:
/// a grounded table, a sealed column (a `Secret`) and an embedding. A
/// `Grounded` value inside a column is stored as JSON and is the
/// compiler's alone to see.
fn not_native(table: &DeclaredTable) -> Option<String> {
    if table.grounded {
        return Some("it is a grounded table".to_string());
    }
    for (column, kind) in table.columns.iter().zip(&table.kinds) {
        match kind {
            ColumnKind::Sealed => return Some(format!("column `{}` holds a `Secret`", column)),
            ColumnKind::Embedding { .. } => return Some(format!("column `{}` holds an `Embedding`", column)),
            _ => {}
        }
    }
    None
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

/// The key's column values, from one public-JSON value per key field in
/// declaration order.
fn key_columns(table: &DeclaredTable, key: &[J]) -> Result<Vec<DbValue>, String> {
    if key.len() != table.keys.len() {
        return Err(format!("`{}.get` takes {} key values, and was given {}", table.name, table.keys.len(), key.len()));
    }
    table
        .keys
        .iter()
        .zip(key)
        .map(|(name, value)| {
            let at = table.columns.iter().position(|column| column == name).ok_or_else(|| format!("table `{}` has no key column `{name}`", table.name))?;
            column_from_json(table.kinds[at], table.nullable[at], value)
        })
        .collect()
}

/// `Book.get(key)` as public JSON: the row, or `null` for no row (an
/// `Option`'s public form). The operation is the runtime's own, so it is
/// recorded and replayed as the interpreter's is.
async fn answer_get(runtime: &Runtime, table: &DeclaredTable, key: &[J]) -> Result<J, RuntimeError> {
    let target = table.target(None).map_err(RuntimeError::Other)?;
    let key = key_columns(table, key).map_err(RuntimeError::Other)?;
    match runtime.table_get(&target, key).await? {
        Some(row) => json_from_row(table, row).map_err(RuntimeError::Other),
        None => Ok(J::Null),
    }
}

/// Register the program's declared tables: a JSON array of
/// [`DeclaredTable`], in the order that gives each table its number.
///
/// # Safety
/// `tables` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_tables(tables: CorvidString) {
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
        unsafe { payload.write(0) };
        return 0;
    }
    let declared = table_numbered(table);
    let call = format!("table:{}.get", declared.name);
    let key: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| panic!("internal compiler error: native code encoded a key of `{call}` that is not JSON: {err}"))
        })
        .collect();
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let task_runtime = runtime.clone();
    let task_table = declared.clone();
    let answer = super::outage::within_deadline(&state.tokio_handle(), async move { answer_get(&task_runtime, &task_table, &key).await });
    let answer = match answer {
        Ok(answer) => answer,
        Err(err) => {
            super::panic_if_replay_runtime_error(&format!("corvid: `{call}`"), &err);
            super::outage::fail_error(format!("corvid: `{call}`: {err}"), &err, &call);
            unsafe { payload.write(0) };
            return 0;
        }
    };
    let bits = unsafe { super::typed_json::decode_answer(&answer, plan, plan_len, typeinfos) }
        .unwrap_or_else(|err| panic!("internal compiler error: a row of `{}` does not decode as the record it was read for: {}", declared.name, err.message()));
    unsafe { payload.write(bits) };
    0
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
        let found = answer_get(&runtime, &table, &[serde_json::json!("978-1")]).await.unwrap();
        assert_eq!(found, serde_json::json!({ "isbn": "978-1", "title": "Dune", "copies": 3, "note": null, "revision": 1 }));
        let missing = answer_get(&runtime, &table, &[serde_json::json!("978-9")]).await.unwrap();
        assert_eq!(missing, J::Null);
    }

    #[tokio::test]
    async fn a_key_of_the_wrong_shape_is_refused_by_name() {
        let (_dir, table) = shelf();
        let runtime = Runtime::builder().build();
        let none = answer_get(&runtime, &table, &[]).await.unwrap_err().to_string();
        assert!(none.contains("`Book.get` takes 1 key values, and was given 0"), "{none}");
        // A number where the key is text: refused, never stored or looked up as something else.
        assert!(answer_get(&runtime, &table, &[serde_json::json!(7)]).await.is_err());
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
        assert!(not_native(&sealed).is_some_and(|why| why.contains("`note` holds a `Secret`")));
        let mut embedded = first;
        embedded.kinds[3] = ColumnKind::Embedding { dimension: 3 };
        assert!(not_native(&embedded).is_some_and(|why| why.contains("`note` holds an `Embedding`")));
        let mut grounded = shelf().1;
        grounded.grounded = true;
        assert!(not_native(&grounded).is_some_and(|why| why.contains("grounded table")));
        let refused = std::panic::catch_unwind(|| read_tables(&serde_json::to_string(&vec![embedded.clone()]).unwrap()));
        assert!(refused.is_err(), "a table with an embedding is never registered");
    }
}
