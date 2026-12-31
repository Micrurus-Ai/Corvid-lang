use crate::errors::RuntimeError;
use rusqlite::{params_from_iter, Connection, OpenFlags};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

// ============================================================================
// Phase 33S3 — opaque DbHandle for the executing SQLite surface.
//
// `DbHandleInner` is the payload of `corvid_vm::Value::DbHandle`. It
// lives in `corvid-runtime` (not `corvid-vm`) for two reasons:
//
//   1. The runtime's `DbHandleRegistry` is the sole authority for
//      allocating handle ids. Putting `DbHandleInner` here means the
//      same crate that owns the registry also owns the type that
//      wraps a registered id; the VM just imports the type.
//
//   2. `Runtime::db_open_tool` must MINT an `Arc<DbHandleInner>` and
//      hand it back to the interpreter (the dispatch path that
//      produces a `Value::DbHandle`). The runtime cannot construct
//      a `Value`, but it CAN construct an `Arc<DbHandleInner>` —
//      the interpreter then wraps the Arc in the Value variant.
//      This keeps the dependency direction clean: corvid-runtime
//      is lower than corvid-vm, so the Arc-shaped boundary is the
//      narrow waist between the two layers.
// ============================================================================

/// Phase 33S3a/b — the opaque, refcounted payload behind
/// `corvid_vm::Value::DbHandle`. Holds the registry slot id the
/// runtime uses to look up the actual `rusqlite::Connection` plus
/// the original opening `path` for diagnostics. Constructed only
/// by [`DbHandleRegistry::open`]; user code reaches this through
/// the typed-Value dispatch surface (`Runtime::db_open_tool`),
/// not directly. The "opaque" half of the brief's promise: with
/// no public constructor outside this module, no `From<u64>` or
/// `Default` impl, and the VM-level JSON marshalling refusing to
/// reconstruct a handle from JSON (`corvid_vm::conv::json_to_value`
/// rejects `Type::DbHandle`), user code structurally cannot
/// fabricate a SQLite connection.
#[derive(Debug)]
pub struct DbHandleInner {
    /// Slot key into `DbHandleRegistry`'s connection table. The
    /// registry is the sole authority for allocating these; the
    /// VM cannot mint an id, and there is no integer→DbHandleInner
    /// conversion exposed in this crate's public API.
    pub handle_id: u64,
    /// Original path the handle was opened against. `":memory:"`
    /// for ephemeral databases; an `[io] root`-relative resolved
    /// absolute path otherwise. Used purely for diagnostics
    /// (e.g. "no recorded db_query event for handle opened at
    /// `./data/app.sqlite`").
    pub path: String,
    registry: std::sync::Weak<DbHandleRegistryInner>,
    writer: Option<std::sync::Arc<tokio::sync::Mutex<()>>>,
}

impl DbHandleInner {
    /// How a program shows this handle, on both engines:
    /// `DbHandle(handle_id: N, path: P)`.
    pub fn shown(&self) -> String {
        format!("DbHandle(handle_id: {}, path: {})", self.handle_id, self.path)
    }

    /// The form a trace, a replay and a run's printed result record this
    /// handle in: a marker naming it, never a value that can be read back
    /// into a handle. Both engines record a handle through this one form.
    pub fn recorded(&self) -> serde_json::Value {
        serde_json::json!({
            "tag": "db_handle_opaque_sentinel",
            "handle_id": self.handle_id,
            "path": self.path,
        })
    }

    /// Construct a new `DbHandleInner`. Public so the VM's
    /// `Value::DbHandle` test fixtures can build handles without
    /// going through a real connection, and so 33S3b's dispatch
    /// path can mint one after `DbHandleRegistry::open` allocates
    /// a slot. Production user code reaches this through
    /// `Runtime::db_open_tool` (33S3b), never directly.
    pub fn new(handle_id: u64, path: impl Into<String>) -> Self {
        Self {
            handle_id,
            path: path.into(),
            registry: std::sync::Weak::new(),
            writer: None,
        }
    }

    /// Take this file's writer turn and keep it until the guard drops.
    /// An `atomic:` block (B09 P7a) holds it from `BEGIN IMMEDIATE` to
    /// its commit or rollback, so other writers wait in the queue rather
    /// than on SQLite's lock, where they could deadlock against it.
    /// `None` for an in-memory database, which has no other writers.
    pub(crate) async fn hold_writer_turn(&self) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        Some(self.writer.clone()?.lock_owned().await)
    }
}

impl Drop for DbHandleInner {
    fn drop(&mut self) {
        if let Some(registry) = self.registry.upgrade() {
            let connection = registry.slots.write().unwrap_or_else(|err| err.into_inner())
                .remove(&self.handle_id);
            drop(connection);
        }
    }
}

/// Phase 33S3d — anchor for the parameter-binding-only guarantee.
/// `DbHandleRegistry::query` and `DbHandleRegistry::execute` are
/// the enforcement sites: every parameter flows through
/// `rusqlite::params_from_iter` over the typed `DbValue` enum,
/// and the typechecker's `List<DbParam>` signature on the
/// `db_query` / `db_execute` tools forces every value through
/// the typed constructors in `std/db.cor` (`db_param_int` /
/// `db_param_text` / etc.). There is no string-interpolation
/// path anywhere on the dispatch — the language and the runtime
/// together prevent SQL injection structurally. The
/// `corvid-guarantees` inverse-coverage sentinel uses this
/// anchor to confirm the registry row is wired to the
/// enforcement code.
pub const GUARANTEE_ID_IO_SOURCE_SQLITE_PARAMETER_BINDING_ONLY: &str =
    "io_source.sqlite_parameter_binding_only";

/// Phase 33S3d — anchor for the write-quarantine guarantee.
/// `DbHandleRegistry::execute` short-circuits with
/// `QuarantineViolation { surface: "db", .. }` when the
/// `quarantine_writes` flag is set (the flag is flipped by
/// `RuntimeBuilder::build` during Substitute-mode replay). The
/// database is provably untouched during replay regardless of
/// SQL contents.
pub const GUARANTEE_ID_IO_SOURCE_SQLITE_WRITE_QUARANTINE_ON_REPLAY: &str =
    "io_source.sqlite_write_quarantine_on_replay";

/// Phase 33S3d — anchor for the read-passthrough guarantee.
/// `DbHandleRegistry::query` is NOT gated by the
/// `quarantine_writes` flag — SQLite reads don't escape the
/// process so the write-quarantine flag is the floor for
/// mutations only. A follow-up slice will add the trace-
/// substitution upper gate (replay db_query against a recorded
/// row event yields the recorded rows; a missing event
/// diverges); 33S3d pins the dispatch-side read-passthrough
/// property so a future refactor can't silently flip the
/// policy and start blocking reads during replay.
pub const GUARANTEE_ID_IO_SOURCE_SQLITE_READ_PASSTHROUGH_ON_REPLAY: &str =
    "io_source.sqlite_read_passthrough_on_replay";

// ============================================================================
// Phase 33S3b — DbHandleRegistry.
//
// The executing `db_open` / `db_query` / `db_execute` stdlib tools
// (declared in `std/db.cor`) need a process-wide table mapping
// handle ids to live `rusqlite::Connection`s. The Corvid program
// receives a `Value::DbHandle(Arc<DbHandleInner>)`; the registry
// is the authority that translates the handle's `handle_id` back
// to a usable connection for `query` / `execute`.
//
// Dropping the last Corvid handle releases its registry slot and closes
// the connection. SQLite rolls back any open transaction on close.
//
// Replay quarantine: `quarantine_writes` is the same shape as
// `IoRuntime::quarantine_writes` and `StoreManager::quarantine_writes`
// — when set, `execute` returns `QuarantineViolation { surface:
// "db", .. }`. Reads (`query`) pass through during replay because
// SQLite reads don't escape the process; the substitution path
// for db_query lives at the dispatch level (33S3c integrates the
// trace-substitution layer alongside the io / http precedents).
// ============================================================================

/// Registry of open SQLite connections keyed by handle id. Held
/// on `Runtime` (single instance per runtime, shared across
/// clones via internal `Arc`). The `Runtime::db_open_tool` /
/// `db_query_tool` / `db_execute_tool` dispatch methods are the
/// public surface that talks to this registry on the program's
/// behalf.
#[derive(Clone, Default)]
pub struct DbHandleRegistry {
    inner: std::sync::Arc<DbHandleRegistryInner>,
}

#[derive(Default)]
struct DbHandleRegistryInner {
    next_id: std::sync::atomic::AtomicU64,
    slots: std::sync::RwLock<
        std::collections::HashMap<u64, std::sync::Arc<Mutex<Connection>>>,
    >,
    /// Phase 33S3b — write-quarantine flag. Set by
    /// `RuntimeBuilder::build` when entering a Substitute-mode
    /// replay; `execute` then short-circuits with
    /// `QuarantineViolation { surface: "db", .. }`. Reads pass
    /// through (sqlite reads don't escape the process; the
    /// substitution path for replay lives at the dispatch level
    /// in 33S3c).
    quarantine_writes: std::sync::atomic::AtomicBool,
}

// Requests can have separate runtimes while opening the same SQLite file.
fn database_writer(conn: &Connection) -> Option<std::sync::Arc<tokio::sync::Mutex<()>>> {
    use std::sync::{Arc, OnceLock, Weak};
    type Writers = std::collections::HashMap<std::path::PathBuf, Weak<tokio::sync::Mutex<()>>>;
    static WRITERS: OnceLock<Mutex<Writers>> = OnceLock::new();
    let file = std::fs::canonicalize(conn.path()?).ok()?;
    let mut writers = WRITERS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    if let Some(writer) = writers.get(&file).and_then(Weak::upgrade) {
        return Some(writer);
    }
    writers.retain(|_, writer| writer.strong_count() > 0);
    let writer = Arc::new(tokio::sync::Mutex::new(()));
    writers.insert(file, Arc::downgrade(&writer));
    Some(writer)
}

impl DbHandleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open a SQLite connection at `path` and register it under a
    /// freshly-allocated handle id. The path is assumed to already
    /// be resolved through any `IoToolPolicy` confinement check
    /// the caller cares about — this method does not consult any
    /// policy. The documented special case `":memory:"` opens an
    /// in-memory database and skips path resolution at the
    /// dispatch layer.
    pub fn open(&self, path: &str) -> Result<std::sync::Arc<DbHandleInner>, RuntimeError> {
        self.open_with(path, OpenFlags::default())
    }

    /// [`Self::open`] for a file that must already be there: a missing
    /// file is a failure, and no empty file is made. Tables open their
    /// databases this way, since only a migration makes one they can use.
    pub fn open_existing(&self, path: &str) -> Result<std::sync::Arc<DbHandleInner>, RuntimeError> {
        let mut flags = OpenFlags::default();
        flags.remove(OpenFlags::SQLITE_OPEN_CREATE);
        self.open_with(path, flags)
    }

    fn open_with(&self, path: &str, flags: OpenFlags) -> Result<std::sync::Arc<DbHandleInner>, RuntimeError> {
        let conn = if path == ":memory:" {
            Connection::open_in_memory().map_err(|err| {
                RuntimeError::Other(format!("std.db sqlite open `:memory:` failed: {err}"))
            })?
        } else {
            Connection::open_with_flags(path, flags).map_err(|err| {
                RuntimeError::Other(format!("std.db sqlite open `{path}` failed: {err}"))
            })?
        };
        // Table columns of money and time compare through these (B09 P8a).
        crate::tables::register_sqlite_collations(&conn)
            .map_err(|err| RuntimeError::Other(format!("std.db sqlite open `{path}` could not register collations: {err}")))?;
        let writer = if path == ":memory:" {
            None
        } else {
            database_writer(&conn)
        };
        let id = self
            .inner
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner
            .slots
            .write()
            .map_err(|err| {
                RuntimeError::Other(format!("std.db registry poisoned: {err}"))
            })?
            .insert(id, std::sync::Arc::new(Mutex::new(conn)));
        Ok(std::sync::Arc::new(DbHandleInner {
            handle_id: id,
            path: path.into(),
            registry: std::sync::Arc::downgrade(&self.inner),
            writer,
        }))
    }

    /// Run a parameterised SELECT against the connection at the
    /// supplied handle id. Returns rows + row_count. Parameter
    /// binding goes through `rusqlite::params_from_iter` over the
    /// typed `DbValue` enum — there is no string interpolation
    /// path; a literal `"'; DROP TABLE users; --"` inside `params`
    /// is bound as data and stored verbatim, not parsed as SQL.
    /// 33S3b's plumbing test pins this property.
    pub fn query(
        &self,
        handle_id: u64,
        sql: &str,
        params: &[DbValue],
    ) -> Result<DbQueryRows, RuntimeError> {
        self.query_converting(handle_id, sql, params, db_value_from_ref)
    }

    /// [`Self::query`] for table reads (B09), which keep a blob's bytes
    /// for a `Bytes` column instead of redacting it. Tables decode each
    /// column by its declared type, so the bytes never reach an agent
    /// as raw query output.
    pub fn query_table_rows(
        &self,
        handle_id: u64,
        sql: &str,
        params: &[DbValue],
    ) -> Result<DbQueryRows, RuntimeError> {
        self.query_converting(handle_id, sql, params, table_value_from_ref)
    }

    fn query_converting(
        &self,
        handle_id: u64,
        sql: &str,
        params: &[DbValue],
        convert: fn(rusqlite::types::ValueRef<'_>) -> DbValue,
    ) -> Result<DbQueryRows, RuntimeError> {
        let conn = self.lookup(handle_id)?;
        let conn = conn.lock().map_err(|err| {
            RuntimeError::Other(format!("std.db connection mutex poisoned: {err}"))
        })?;
        let sql_params = params.iter().map(db_value_to_sql_value).collect::<Vec<_>>();
        let mut stmt = conn.prepare(sql).map_err(redacted_sql_error)?;
        if !stmt.readonly() {
            return Err(RuntimeError::Other("std.db query requires a read-only statement".into()));
        }
        let column_names = stmt
            .column_names()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let rows = stmt
            .query_map(params_from_iter(sql_params), |row| {
                let mut cells = BTreeMap::new();
                for (index, name) in column_names.iter().enumerate() {
                    let value = row.get_ref(index)?;
                    let db_value = convert(value);
                    cells.insert(
                        name.clone(),
                        DbCell {
                            kind: db_value.kind().to_string(),
                            value: db_value,
                            redacted: false,
                        },
                    );
                }
                Ok(cells)
            })
            .map_err(redacted_sql_error)?;
        let mut collected = Vec::new();
        for row in rows {
            collected.push(row.map_err(redacted_sql_error)?);
        }
        Ok(DbQueryRows {
            row_count: collected.len(),
            rows: collected,
        })
    }

    /// Run a parameterised INSERT / UPDATE / DELETE / DDL against
    /// the connection at the supplied handle id. Refused with
    /// `QuarantineViolation { surface: "db", .. }` when the
    /// registry is in replay write-quarantine mode. Parameter
    /// binding goes through `params_from_iter` over typed
    /// `DbValue`s — the same injection-resistant path as `query`.
    pub fn execute(
        &self,
        handle_id: u64,
        sql: &str,
        params: &[DbValue],
    ) -> Result<DbExecuteResult, RuntimeError> {
        if self
            .inner
            .quarantine_writes
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(RuntimeError::QuarantineViolation {
                surface: "db".to_string(),
                detail: format!(
                    "blocked an unrecorded `db_execute` call against handle {handle_id} \
                     during replay-mode quarantine. A replayed run must not mutate the \
                     database; if the program's recorded trace does not carry the \
                     equivalent execute event, the replay diverges rather than re-issuing \
                     the SQL."
                ),
            });
        }
        let conn = self.lookup(handle_id)?;
        let conn = conn.lock().map_err(|err| {
            RuntimeError::Other(format!("std.db connection mutex poisoned: {err}"))
        })?;
        let sql_params = params.iter().map(db_value_to_sql_value).collect::<Vec<_>>();
        let rows_affected = conn
            .execute(sql, params_from_iter(sql_params))
            .map_err(redacted_sql_error)?;
        Ok(DbExecuteResult {
            rows_affected: rows_affected as u64,
            // Read under the same lock as the write, so it is this
            // statement's row and no other writer's.
            last_insert_rowid: conn.last_insert_rowid(),
        })
    }

    pub(crate) async fn execute_queued(
        &self,
        handle: &DbHandleInner,
        sql: &str,
        params: &[DbValue],
    ) -> Result<DbExecuteResult, RuntimeError> {
        self.execute_queued_timed(handle, sql, params).await.0
    }

    /// [`Self::execute_queued`], with how long the write waited for its
    /// turn in the writer queue, for a table operation's timing.
    pub(crate) async fn execute_queued_timed(
        &self,
        handle: &DbHandleInner,
        sql: &str,
        params: &[DbValue],
    ) -> (Result<DbExecuteResult, RuntimeError>, std::time::Duration) {
        let asked = std::time::Instant::now();
        let turn = self.writer_turn(handle).await;
        let waited = asked.elapsed();
        let result = match turn {
            Ok(_turn) => self.execute(handle.handle_id, sql, params),
            Err(error) => Err(error),
        };
        (result, waited)
    }

    /// The writer queue's turn for an autocommit write, held until it
    /// drops; none for a read-only handle or inside an explicit
    /// transaction.
    async fn writer_turn<'a>(&self, handle: &'a DbHandleInner) -> Result<Option<tokio::sync::MutexGuard<'a, ()>>, RuntimeError> {
        Ok(if let Some(writer) = &handle.writer {
            let conn = self.lookup(handle.handle_id)?;
            let autocommit = conn
                .lock()
                .map_err(|err| RuntimeError::Other(format!("std.db connection mutex poisoned: {err}")))?
                .is_autocommit();
            // An explicit transaction may already own SQLite's write lock.
            // Let its statements (especially commit and rollback) finish.
            if autocommit && !self.is_write_quarantined() {
                Some(writer.lock().await)
            } else {
                None
            }
        } else {
            None
        })
    }

    /// Flip into replay-quarantine mode. Subsequent `execute`
    /// calls fail closed with `QuarantineViolation { surface:
    /// "db", .. }`. Called by `RuntimeBuilder::build` when
    /// entering Substitute-mode replay.
    pub fn quarantine_writes(&self) {
        self.inner
            .quarantine_writes
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// True when this registry refuses live `execute` calls.
    /// Test helper + introspection.
    pub fn is_write_quarantined(&self) -> bool {
        self.inner
            .quarantine_writes
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The live connection behind `handle_id`, with any encryption key
    /// applied, for reading its catalog (the start check's
    /// `LiveSqliteHistory`).
    pub(crate) fn connection(&self, handle_id: u64) -> Result<std::sync::Arc<Mutex<Connection>>, RuntimeError> {
        self.lookup(handle_id)
    }

    fn lookup(
        &self,
        handle_id: u64,
    ) -> Result<std::sync::Arc<Mutex<Connection>>, RuntimeError> {
        self.inner
            .slots
            .read()
            .map_err(|err| {
                RuntimeError::Other(format!("std.db registry poisoned: {err}"))
            })?
            .get(&handle_id)
            .cloned()
            .ok_or_else(|| {
                RuntimeError::Other(format!(
                    "std.db dispatch received an unregistered handle id `{handle_id}` — \
                     the handle was either forged or already released. Handles can \
                     only be minted by `db_open` and remain valid for the runtime's \
                     lifetime."
                ))
            })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DbValue {
    Null,
    Integer(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    /// B09 P8c — a `Bytes` table column's value. Only table reads
    /// produce one (see [`DbRegistry::query_table_rows`]); `std.db`
    /// queries still report a blob as redacted text.
    Bytes(Vec<u8>),
}

impl DbValue {
    /// The values a `std:db` call binds, from its `List<DbParam>` written
    /// as JSON. Each parameter's `value_kind` names which of `int_value`,
    /// `float_value`, `string_value` or `bool_value` carries the value.
    /// Both engines bind parameters through this one rule, so text that
    /// looks like SQL is always bound as data, and a kind that is none of
    /// the five is refused alike: bound as `NULL`, a misspelled kind would
    /// store a missing value and say nothing.
    pub fn from_params(params: &[serde_json::Value]) -> Result<Vec<DbValue>, RuntimeError> {
        params.iter().enumerate().map(|(index, param)| Self::from_param(index + 1, param)).collect()
    }

    fn from_param(place: usize, param: &serde_json::Value) -> Result<DbValue, RuntimeError> {
        use serde_json::Value;
        let kind = param.get("value_kind").and_then(Value::as_str).unwrap_or_default();
        let held = |field: &str| param.get(field).cloned().unwrap_or(Value::Null);
        let bound = match kind {
            "Int" => held("int_value").as_i64().map(DbValue::Integer),
            "Float" => held("float_value").as_f64().map(DbValue::Float),
            "String" => held("string_value").as_str().map(|text| DbValue::Text(text.to_string())),
            "Bool" => held("bool_value").as_bool().map(DbValue::Bool),
            "Null" => Some(DbValue::Null),
            other => {
                return Err(RuntimeError::Other(format!(
                    "std.db: parameter {place} has the kind `{other}`, which is not one a database takes: \
                     `Int`, `Float`, `String`, `Bool` or `Null`. `db_param_int(...)`, `db_param_text(...)` \
                     and the others like them set it for you"
                )))
            }
        };
        bound.ok_or_else(|| RuntimeError::Other(format!("std.db: parameter {place} is a `{kind}` and holds none")))
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Null => "Null",
            Self::Integer(_) => "Int",
            Self::Float(_) => "Float",
            Self::Text(_) => "String",
            Self::Bool(_) => "Bool",
            Self::Bytes(_) => "Bytes",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DbCell {
    pub kind: String,
    pub value: DbValue,
    pub redacted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DbQueryRows {
    pub rows: Vec<BTreeMap<String, DbCell>>,
    pub row_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbExecuteResult {
    pub rows_affected: u64,
    /// On SQLite, the row id of the row this statement inserted, read
    /// under the lock the statement ran under; `0` where the engine does
    /// not report one. A table that numbers its rows reads the number it
    /// gave here.
    pub last_insert_rowid: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbDecodeError {
    pub field_path: String,
    pub expected_type: String,
    pub received_kind: String,
    pub message: String,
}

pub struct SqliteDbRuntime {
    conn: Mutex<Connection>,
}

pub struct PostgresDbRuntime {
    client: Mutex<postgres::Client>,
}

impl SqliteDbRuntime {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        let conn = Connection::open(path.as_ref()).map_err(|err| {
            RuntimeError::Other(format!(
                "std.db sqlite open failed for `{}`: {err}",
                path.as_ref().display()
            ))
        })?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory() -> Result<Self, RuntimeError> {
        let conn = Connection::open_in_memory()
            .map_err(|err| RuntimeError::Other(format!("std.db sqlite open failed: {err}")))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn execute(&self, sql: &str, params: &[DbValue]) -> Result<DbExecuteResult, RuntimeError> {
        let sql_params = params.iter().map(db_value_to_sql_value).collect::<Vec<_>>();
        let conn = self.conn.lock().unwrap();
        let rows_affected = conn.execute(sql, params_from_iter(sql_params)).map_err(redacted_sql_error)?;
        Ok(DbExecuteResult {
            rows_affected: rows_affected as u64,
            last_insert_rowid: conn.last_insert_rowid(),
        })
    }

    pub fn execute_batch_transaction(&self, statements: &[&str]) -> Result<DbExecuteResult, RuntimeError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = crate::sqlite_writes::begin(&mut conn).map_err(redacted_sql_error)?;
        let mut rows_affected = 0_u64;
        for statement in statements {
            rows_affected = rows_affected.saturating_add(
                tx.execute(statement, [])
                    .map_err(redacted_sql_error)? as u64,
            );
        }
        tx.commit().map_err(redacted_sql_error)?;
        Ok(DbExecuteResult { rows_affected, last_insert_rowid: 0 })
    }

    pub fn query(&self, sql: &str, params: &[DbValue]) -> Result<DbQueryRows, RuntimeError> {
        let conn = self.conn.lock().unwrap();
        let sql_params = params.iter().map(db_value_to_sql_value).collect::<Vec<_>>();
        let mut stmt = conn.prepare(sql).map_err(redacted_sql_error)?;
        let column_names = stmt
            .column_names()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let rows = stmt
            .query_map(params_from_iter(sql_params), |row| {
                let mut cells = BTreeMap::new();
                for (index, name) in column_names.iter().enumerate() {
                    let value = row.get_ref(index)?;
                    let db_value = db_value_from_ref(value);
                    cells.insert(
                        name.clone(),
                        DbCell {
                            kind: db_value.kind().to_string(),
                            value: db_value,
                            redacted: false,
                        },
                    );
                }
                Ok(cells)
            })
            .map_err(redacted_sql_error)?;
        let mut collected = Vec::new();
        for row in rows {
            collected.push(row.map_err(redacted_sql_error)?);
        }
        Ok(DbQueryRows {
            row_count: collected.len(),
            rows: collected,
        })
    }
}

impl PostgresDbRuntime {
    pub fn connect(dsn: &str) -> Result<Self, RuntimeError> {
        let client = postgres::Client::connect(dsn, postgres::NoTls)
            .map_err(redacted_postgres_error)?;
        Ok(Self {
            client: Mutex::new(client),
        })
    }

    pub fn execute(&self, sql: &str, params: &[DbValue]) -> Result<DbExecuteResult, RuntimeError> {
        let params = params
            .iter()
            .map(db_value_to_postgres_param)
            .collect::<Vec<_>>();
        let param_refs = params
            .iter()
            .map(|value| value as &(dyn postgres::types::ToSql + Sync))
            .collect::<Vec<_>>();
        let rows_affected = self
            .client
            .lock()
            .unwrap()
            .execute(sql, &param_refs)
            .map_err(redacted_postgres_error)?;
        Ok(DbExecuteResult { rows_affected, last_insert_rowid: 0 })
    }

    pub fn query(&self, sql: &str, params: &[DbValue]) -> Result<DbQueryRows, RuntimeError> {
        let params = params
            .iter()
            .map(db_value_to_postgres_param)
            .collect::<Vec<_>>();
        let param_refs = params
            .iter()
            .map(|value| value as &(dyn postgres::types::ToSql + Sync))
            .collect::<Vec<_>>();
        let rows = self
            .client
            .lock()
            .unwrap()
            .query(sql, &param_refs)
            .map_err(redacted_postgres_error)?;
        let mut collected = Vec::new();
        for row in rows {
            let mut cells = BTreeMap::new();
            for column in row.columns() {
                let name = column.name().to_string();
                let value = postgres_cell_value(&row, &name);
                cells.insert(
                    name,
                    DbCell {
                        kind: value.kind().to_string(),
                        value,
                        redacted: false,
                    },
                );
            }
            collected.push(cells);
        }
        Ok(DbQueryRows {
            row_count: collected.len(),
            rows: collected,
        })
    }
}

pub fn decode_string(
    row: &BTreeMap<String, DbCell>,
    field: &str,
) -> Result<String, DbDecodeError> {
    let cell = row.get(field).ok_or_else(|| DbDecodeError {
        field_path: field.to_string(),
        expected_type: "String".to_string(),
        received_kind: "missing".to_string(),
        message: "missing column".to_string(),
    })?;
    match &cell.value {
        DbValue::Text(value) => Ok(value.clone()),
        other => Err(DbDecodeError {
            field_path: field.to_string(),
            expected_type: "String".to_string(),
            received_kind: other.kind().to_string(),
            message: "wrong value kind".to_string(),
        }),
    }
}

pub fn decode_i64(row: &BTreeMap<String, DbCell>, field: &str) -> Result<i64, DbDecodeError> {
    let cell = row.get(field).ok_or_else(|| DbDecodeError {
        field_path: field.to_string(),
        expected_type: "Int".to_string(),
        received_kind: "missing".to_string(),
        message: "missing column".to_string(),
    })?;
    match &cell.value {
        DbValue::Integer(value) => Ok(*value),
        other => Err(DbDecodeError {
            field_path: field.to_string(),
            expected_type: "Int".to_string(),
            received_kind: other.kind().to_string(),
            message: "wrong value kind".to_string(),
        }),
    }
}

fn db_value_to_sql_value(value: &DbValue) -> rusqlite::types::Value {
    match value {
        DbValue::Null => rusqlite::types::Value::Null,
        DbValue::Integer(value) => rusqlite::types::Value::Integer(*value),
        DbValue::Float(value) => rusqlite::types::Value::Real(*value),
        DbValue::Text(value) => rusqlite::types::Value::Text(value.clone()),
        DbValue::Bool(value) => rusqlite::types::Value::Integer(i64::from(*value)),
        DbValue::Bytes(value) => rusqlite::types::Value::Blob(value.clone()),
    }
}

#[derive(Debug)]
pub(crate) enum PostgresParam {
    Null(Option<String>),
    Integer(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Bytes(Vec<u8>),
}

impl postgres::types::ToSql for PostgresParam {
    fn to_sql(
        &self,
        ty: &postgres::types::Type,
        out: &mut postgres::types::private::BytesMut,
    ) -> Result<postgres::types::IsNull, Box<dyn std::error::Error + Sync + Send>> {
        match self {
            Self::Null(value) => value.to_sql(ty, out),
            Self::Integer(value) => value.to_sql(ty, out),
            Self::Float(value) => value.to_sql(ty, out),
            Self::Text(value) => value.to_sql(ty, out),
            Self::Bool(value) => value.to_sql(ty, out),
            Self::Bytes(value) => value.to_sql(ty, out),
        }
    }

    fn accepts(_ty: &postgres::types::Type) -> bool {
        true
    }

    postgres::types::to_sql_checked!();
}

pub(crate) fn db_value_to_postgres_param(value: &DbValue) -> PostgresParam {
    match value {
        DbValue::Null => PostgresParam::Null(None),
        DbValue::Integer(value) => PostgresParam::Integer(*value),
        DbValue::Float(value) => PostgresParam::Float(*value),
        DbValue::Text(value) => PostgresParam::Text(value.clone()),
        DbValue::Bool(value) => PostgresParam::Bool(*value),
        DbValue::Bytes(value) => PostgresParam::Bytes(value.clone()),
    }
}

pub(crate) fn postgres_cell_value(row: &postgres::Row, name: &str) -> DbValue {
    if let Ok(value) = row.try_get::<_, Option<String>>(name) {
        return value.map(DbValue::Text).unwrap_or(DbValue::Null);
    }
    if let Ok(value) = row.try_get::<_, Option<i64>>(name) {
        return value.map(DbValue::Integer).unwrap_or(DbValue::Null);
    }
    if let Ok(value) = row.try_get::<_, Option<i32>>(name) {
        return value
            .map(|value| DbValue::Integer(i64::from(value)))
            .unwrap_or(DbValue::Null);
    }
    if let Ok(value) = row.try_get::<_, Option<f64>>(name) {
        return value.map(DbValue::Float).unwrap_or(DbValue::Null);
    }
    if let Ok(value) = row.try_get::<_, Option<bool>>(name) {
        return value.map(DbValue::Bool).unwrap_or(DbValue::Null);
    }
    if let Ok(value) = row.try_get::<_, Option<Vec<u8>>>(name) {
        return value.map(DbValue::Bytes).unwrap_or(DbValue::Null);
    }
    DbValue::Text("<unsupported:redacted>".to_string())
}

fn db_value_from_ref(value: rusqlite::types::ValueRef<'_>) -> DbValue {
    match value {
        rusqlite::types::ValueRef::Null => DbValue::Null,
        rusqlite::types::ValueRef::Integer(value) => DbValue::Integer(value),
        rusqlite::types::ValueRef::Real(value) => DbValue::Float(value),
        rusqlite::types::ValueRef::Text(value) => {
            DbValue::Text(String::from_utf8_lossy(value).to_string())
        }
        rusqlite::types::ValueRef::Blob(_) => DbValue::Text("<blob:redacted>".to_string()),
    }
}

/// A cell as a table read sees it: a blob keeps its bytes.
fn table_value_from_ref(value: rusqlite::types::ValueRef<'_>) -> DbValue {
    match value {
        rusqlite::types::ValueRef::Blob(bytes) => DbValue::Bytes(bytes.to_vec()),
        other => db_value_from_ref(other),
    }
}

fn redacted_sql_error(err: rusqlite::Error) -> RuntimeError {
    RuntimeError::Other(format!("std.db sqlite error: {err}; values redacted"))
}

fn redacted_postgres_error(err: postgres::Error) -> RuntimeError {
    RuntimeError::Other(format!("std.db postgres error: {}; values redacted", crate::library_error::message(&err)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `DbParam` binds the field its kind names, on both engines, and a
    /// kind that is none of the five is refused by name and place.
    #[test]
    fn a_db_param_binds_the_field_its_kind_names() {
        let param = |kind: &str| {
            serde_json::json!({
                "name": "p", "value_kind": kind, "redacted": false,
                "int_value": 7, "float_value": 2.5, "string_value": "'; drop table t; --", "bool_value": true,
            })
        };
        let bound = DbValue::from_params(&["Int", "Float", "String", "Bool", "Null"].map(param)).expect("the five kinds bind");
        assert_eq!(
            bound,
            [DbValue::Integer(7), DbValue::Float(2.5), DbValue::Text("'; drop table t; --".to_string()), DbValue::Bool(true), DbValue::Null]
        );

        for kind in ["Text", "string", "Integer", ""] {
            let why = DbValue::from_params(&[param("Int"), param(kind)]).expect_err("a kind that is none of the five").to_string();
            assert!(why.contains(&format!("parameter 2 has the kind `{kind}`")) && why.contains("`String`"), "{why}");
        }
        // A number JSON cannot hold is written as null.
        let not_a_number = serde_json::json!({ "value_kind": "Float", "float_value": null });
        assert!(DbValue::from_params(&[not_a_number]).unwrap_err().to_string().contains("parameter 1 is a `Float` and holds none"));
    }

    #[test]
    fn sqlite_execute_query_and_decode_round_trip() {
        let db = SqliteDbRuntime::open_in_memory().expect("sqlite");
        db.execute(
            "create table users(id integer primary key, email text not null)",
            &[],
        )
        .expect("create");
        let inserted = db
            .execute(
                "insert into users(id, email) values (?1, ?2)",
                &[
                    DbValue::Integer(7),
                    DbValue::Text("dev@example.com".to_string()),
                ],
            )
            .expect("insert");
        assert_eq!(inserted.rows_affected, 1);

        let rows = db
            .query(
                "select id, email from users where id = ?1",
                &[DbValue::Integer(7)],
            )
            .expect("query");
        assert_eq!(rows.row_count, 1);
        assert_eq!(decode_i64(&rows.rows[0], "id").unwrap(), 7);
        assert_eq!(
            decode_string(&rows.rows[0], "email").unwrap(),
            "dev@example.com"
        );
    }

    #[test]
    fn sqlite_transaction_rolls_back_on_failure() {
        let db = SqliteDbRuntime::open_in_memory().expect("sqlite");
        db.execute("create table tasks(id integer primary key)", &[])
            .expect("create");
        let failed = db.execute_batch_transaction(&[
            "insert into tasks(id) values (1)",
            "insert into missing_table(id) values (2)",
        ]);
        assert!(failed.is_err());
        let rows = db.query("select id from tasks", &[]).expect("query");
        assert_eq!(rows.row_count, 0);
    }

    #[test]
    fn sqlite_decode_reports_missing_and_wrong_kind() {
        let db = SqliteDbRuntime::open_in_memory().expect("sqlite");
        db.execute("create table users(id integer primary key)", &[])
            .expect("create");
        db.execute("insert into users(id) values (?1)", &[DbValue::Integer(1)])
            .expect("insert");
        let rows = db.query("select id from users", &[]).expect("query");

        let missing = decode_string(&rows.rows[0], "email").expect_err("missing");
        assert_eq!(missing.received_kind, "missing");
        let wrong = decode_string(&rows.rows[0], "id").expect_err("wrong kind");
        assert_eq!(wrong.received_kind, "Int");
    }

    #[test]
    fn postgres_runtime_uses_real_driver_and_redacts_connection_error() {
        let err = match PostgresDbRuntime::connect(
            "host=127.0.0.1 port=1 user=corvid dbname=corvid connect_timeout=1",
        ) {
            Ok(_) => panic!("port 1 should not accept postgres"),
            Err(err) => err,
        };
        let rendered = err.to_string();
        assert!(rendered.contains("std.db postgres error"), "{rendered}");
        assert!(rendered.contains("values redacted"), "{rendered}");
    }

    // -------- Phase 33S3b — DbHandleRegistry plumbing tests --------

    #[tokio::test]
    async fn writer_queue_is_per_file_and_cancelled_waiters_do_not_write() {
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.db");
        let first = DbHandleRegistry::new();
        let second = DbHandleRegistry::new();
        let owner = first.open(path.to_str().unwrap()).unwrap();
        let peer = second.open(path.to_str().unwrap()).unwrap();
        let other = second.open(dir.path().join("other.db").to_str().unwrap()).unwrap();

        first.execute_queued(&owner, "CREATE TABLE notes(id INTEGER)", &[]).await.unwrap();
        first.execute_queued(&owner, "BEGIN IMMEDIATE", &[]).await.unwrap();
        let turn = owner.writer.as_ref().unwrap().lock().await;
        let insert = "INSERT INTO notes VALUES (1)";
        assert!(tokio::time::timeout(
            Duration::from_millis(20), second.execute_queued(&peer, insert, &[])
        ).await.is_err());
        second.execute_queued(&other, "CREATE TABLE other(id INTEGER)", &[]).await.unwrap();
        assert_eq!(second.query(peer.handle_id, "SELECT id FROM notes", &[]).unwrap().row_count, 0);
        // The owner can release SQLite's lock even with a waiting writer.
        first.execute_queued(&owner, insert, &[]).await.unwrap();
        first.execute_queued(&owner, "ROLLBACK", &[]).await.unwrap();
        drop(turn);
        second.execute_queued(&peer, insert, &[]).await.unwrap();
        assert_eq!(second.query(peer.handle_id, "SELECT id FROM notes", &[]).unwrap().row_count, 1);
    }

    #[test]
    fn final_handle_drop_rolls_back_and_releases_the_write_lock() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.db");
        let registry = DbHandleRegistry::new();
        let writer = registry.open(path.to_str().unwrap()).unwrap();
        let reader = registry.open(path.to_str().unwrap()).unwrap();
        let id = writer.handle_id;
        registry.execute(id, "CREATE TABLE notes(id INTEGER PRIMARY KEY)", &[]).unwrap();
        registry.execute(id, "BEGIN IMMEDIATE", &[]).unwrap();
        let alias = writer.clone();
        drop(writer);
        registry.execute(alias.handle_id, "INSERT INTO notes VALUES (1)", &[]).unwrap();
        drop(alias);
        assert!(registry.query(id, "SELECT 1", &[]).is_err());
        registry.execute(reader.handle_id, "INSERT INTO notes VALUES (1)", &[]).unwrap();
        assert_eq!(registry.query(reader.handle_id, "SELECT id FROM notes", &[]).unwrap().row_count, 1);
    }

    /// 33S3b — the registry round-trips a :memory: connection
    /// end-to-end: open, create, parameterized insert, query.
    /// This is the plumbing-layer equivalent of 33S2a's
    /// HttpEgressPolicy unit tests — load-bearing acceptance
    /// that the dispatch-level methods actually work against
    /// rusqlite.
    #[test]
    fn db_handle_registry_round_trip_against_memory_database() {
        let reg = DbHandleRegistry::new();
        let handle = reg.open(":memory:").expect("open :memory:");
        assert_eq!(handle.path, ":memory:");
        let id = handle.handle_id;

        reg.execute(
            id,
            "CREATE TABLE users(id INTEGER PRIMARY KEY, email TEXT NOT NULL)",
            &[],
        )
        .expect("create");
        let inserted = reg
            .execute(
                id,
                "INSERT INTO users(id, email) VALUES (?, ?)",
                &[DbValue::Integer(1), DbValue::Text("alice@example.com".into())],
            )
            .expect("insert");
        assert_eq!(inserted.rows_affected, 1);
        let rows = reg
            .query(id, "SELECT email FROM users WHERE id = ?", &[DbValue::Integer(1)])
            .expect("select");
        assert_eq!(rows.row_count, 1);
        let email = match rows.rows[0].get("email").map(|c| &c.value) {
            Some(DbValue::Text(s)) => s.clone(),
            other => panic!("expected Text email, got {other:?}"),
        };
        assert_eq!(email, "alice@example.com");
    }

    /// 33S3b — **the load-bearing injection-proof test**. A
    /// parameter whose `DbValue::Text` carries SQL syntax —
    /// `"'; DROP TABLE users; --"` — is bound as DATA and stored
    /// verbatim. The table still exists after the insert; the
    /// stored email is the exact metacharacter-laden string,
    /// not interpolated as SQL.
    ///
    /// This proves the structural property the executing SQLite
    /// surface advertises: `params_from_iter` never sees the
    /// string as SQL because the parameter binding goes through
    /// rusqlite's typed value path, not through string
    /// concatenation. There is no `format!("...{}...")` anywhere
    /// on the dispatch path; the typechecker's `List<DbParam>`
    /// signature forces every user value through the typed
    /// constructors.
    #[test]
    fn db_param_text_with_sql_metacharacters_is_bound_as_data() {
        let reg = DbHandleRegistry::new();
        let handle = reg.open(":memory:").expect("open :memory:");
        let id = handle.handle_id;

        reg.execute(
            id,
            "CREATE TABLE users(id INTEGER PRIMARY KEY, email TEXT NOT NULL)",
            &[],
        )
        .expect("create");

        let attack = "'; DROP TABLE users; --";
        reg.execute(
            id,
            "INSERT INTO users(id, email) VALUES (?, ?)",
            &[DbValue::Integer(1), DbValue::Text(attack.into())],
        )
        .expect("insert with attack string");

        // The table must still exist (DROP would have removed it
        // if the string had been interpolated as SQL).
        let count = reg
            .query(id, "SELECT count(*) AS c FROM users", &[])
            .expect("count query — proves the table survived");
        assert_eq!(count.row_count, 1);
        let n = match count.rows[0].get("c").map(|c| &c.value) {
            Some(DbValue::Integer(n)) => *n,
            other => panic!("expected Integer count, got {other:?}"),
        };
        assert_eq!(n, 1, "the attack string must not have dropped the table");

        // The stored email must be the EXACT metacharacter string
        // — not parsed, not escaped, not transformed.
        let rows = reg
            .query(id, "SELECT email FROM users WHERE id = ?", &[DbValue::Integer(1)])
            .expect("select stored email");
        let email = match rows.rows[0].get("email").map(|c| &c.value) {
            Some(DbValue::Text(s)) => s.clone(),
            other => panic!("expected Text email, got {other:?}"),
        };
        assert_eq!(
            email, attack,
            "the stored string must be the verbatim parameter, never interpolated"
        );
    }

    /// 33S3b — write-quarantine refuses `execute` calls during
    /// Substitute-mode replay. The `quarantine_writes` flag is
    /// the same shape as `IoRuntime::quarantine_writes` and
    /// `StoreManager::quarantine_writes`; this test pins the
    /// SQLite parallel.
    #[test]
    fn db_handle_registry_quarantine_blocks_execute_with_db_surface_violation() {
        let reg = DbHandleRegistry::new();
        let handle = reg.open(":memory:").expect("open :memory:");
        reg.quarantine_writes();
        assert!(reg.is_write_quarantined());

        let err = reg
            .execute(
                handle.handle_id,
                "INSERT INTO users(id) VALUES (?)",
                &[DbValue::Integer(1)],
            )
            .expect_err("execute must refuse during write-quarantine");
        match err {
            RuntimeError::QuarantineViolation { surface, .. } => {
                assert_eq!(surface, "db", "quarantine surface must be `db`");
            }
            other => panic!("expected QuarantineViolation, got {other:?}"),
        }
    }

    /// 33S3b — write-quarantine does NOT block `query` (reads
    /// pass through during replay; the trace-substitution layer
    /// 33S3c integrates is the upper gate). This test pins the
    /// read-pass-through property so a future refactor can't
    /// silently start blocking reads.
    #[test]
    fn db_handle_registry_quarantine_does_not_block_query() {
        let reg = DbHandleRegistry::new();
        let handle = reg.open(":memory:").expect("open :memory:");
        reg.execute(
            handle.handle_id,
            "CREATE TABLE t(x INTEGER)",
            &[],
        )
        .expect("setup table");
        reg.execute(
            handle.handle_id,
            "INSERT INTO t(x) VALUES (?)",
            &[DbValue::Integer(42)],
        )
        .expect("setup row");

        reg.quarantine_writes();

        // Query passes through.
        let rows = reg
            .query(handle.handle_id, "SELECT x FROM t", &[])
            .expect("query must pass through during write-quarantine");
        assert_eq!(rows.row_count, 1);
    }

    /// 33S3b — looking up an unregistered handle id is a
    /// structured error. Names the property: handles are
    /// minted only by `db_open` and cannot be forged.
    #[test]
    fn db_handle_registry_rejects_unregistered_handle_id() {
        let reg = DbHandleRegistry::new();
        let err = reg
            .query(99999, "SELECT 1", &[])
            .expect_err("unregistered id must be refused");
        let msg = err.to_string();
        assert!(
            msg.contains("unregistered handle id") && msg.contains("99999"),
            "diagnostic must name the property; got: {msg}"
        );
    }
}
