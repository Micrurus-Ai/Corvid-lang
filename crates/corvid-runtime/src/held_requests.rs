//! The store of requests held for approval (`held_requests.sqlite`), in
//! the form every Corvid server reads and writes.
//!
//! When a request reaches `approve`, its approval is queued and the
//! request itself is held until a reviewer decides: the name of its
//! handler, and its arguments as the public JSON of their declared types.
//! The store is beside the approval queue in the server's data directory.
//! One store and one form, so a request held by one server can be approved
//! by another.
//!
//! This is the storage. Turning a server's own values into the held JSON
//! and back is that server's part.
//!
//! An argument that cannot be written faithfully is refused before it
//! would be held, never stored as something else: a `Secret`, whose
//! encoding is the redaction marker ([`unstorable`],
//! [`unholdable_entry_points`]).
//!
//! An upload is held by its checksum: its file is kept in
//! `kept_uploads/` beside the store (`crate::kept_uploads`) and the held
//! argument names it. The store owns those files: a kept file is deleted
//! once no held request names it, and [`HeldRequestStore::sweep_kept`]
//! removes, at start, one that no request ever came to name. Both servers
//! keep and read back uploads through that code.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use corvid_ir::IrAgent;
use corvid_types::Type;
use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::kept_uploads::{kept_name, KeptUploads, SWEEP_GRACE};

/// One held request, as stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    /// The handler the request runs.
    pub agent: String,
    /// Its arguments, each the public JSON of its parameter's type.
    pub arguments: Vec<serde_json::Value>,
    /// The public sentence of the last failed approved run, for a reviewer
    /// reading why the approval is still pending.
    pub last_handler_error: Option<String>,
    /// The key of what the request did, recorded call by call
    /// (`crate::held_record`), so an approval's run does none of it again.
    /// `None` for a request held by a release that kept no record: it runs
    /// from its start as it did then.
    pub record_key: Option<String>,
}

/// The held-request store in a server's data directory.
pub struct HeldRequestStore {
    conn: Mutex<Connection>,
    dir: PathBuf,
}

/// The file the store is kept in, beside the approval queue.
pub fn held_store_in(data_dir: &Path) -> PathBuf {
    data_dir.join("held_requests.sqlite")
}

impl HeldRequestStore {
    /// The store in `dir`, made if it is not there.
    pub fn open(dir: &Path) -> Result<Self, String> {
        Ok(Self { conn: Mutex::new(open_store(&held_store_in(dir))?), dir: dir.to_path_buf() })
    }

    /// Hold `arguments` for `agent` under `approval_id`. An argument that
    /// is a held upload names its kept file, which this request now owns;
    /// the file is kept before this row is written
    /// (`crate::kept_uploads`).
    pub fn hold(&self, approval_id: &str, agent: &str, arguments: Vec<serde_json::Value>) -> Result<(), String> {
        self.hold_with_record(approval_id, agent, arguments, None)
    }

    /// Hold the request as [`Self::hold`] does, with the key its first run
    /// recorded its calls under (`crate::held_record`), so each approval's
    /// run is served them.
    pub fn hold_with_record(&self, approval_id: &str, agent: &str, arguments: Vec<serde_json::Value>, record_key: Option<&str>) -> Result<(), String> {
        let kept: Vec<String> = arguments.iter().filter_map(kept_name).map(str::to_string).collect();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|error| error.to_string())?;
        let replaced = names_of(&tx, approval_id)?;
        let replaced_record = record_key_of(&tx, approval_id)?;
        tx.execute(
            "insert or replace into held_requests (approval_id, agent, args_json, last_handler_error, created_ms, record_key)
             values (?1, ?2, ?3, null, ?4, ?5)",
            params![approval_id, agent, serde_json::Value::Array(arguments).to_string(), crate::tracing::now_ms() as i64, record_key],
        )
        .map_err(|error| error.to_string())?;
        if let Some(replaced) = replaced_record.filter(|replaced| Some(replaced.as_str()) != record_key) {
            drop_unnamed_record(&tx, &replaced)?;
        }
        tx.execute("delete from kept_uploads where approval_id = ?1", params![approval_id]).map_err(|error| error.to_string())?;
        for name in &kept {
            tx.execute("insert into kept_uploads (approval_id, name) values (?1, ?2)", params![approval_id, name])
                .map_err(|error| error.to_string())?;
        }
        let unnamed = no_longer_named(&tx, replaced)?;
        tx.commit().map_err(|error| error.to_string())?;
        delete_kept(&self.dir, &unnamed);
        Ok(())
    }

    /// The request held under `approval_id`; `Ok(None)` when none is.
    pub fn get(&self, approval_id: &str) -> Result<Option<Held>, String> {
        let row: Option<(String, String, Option<String>, Option<String>)> = self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "select agent, args_json, last_handler_error, record_key from held_requests where approval_id = ?1",
                params![approval_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let Some((agent, args_json, last_handler_error, record_key)) = row else { return Ok(None) };
        let arguments = serde_json::from_str(&args_json).map_err(|error| format!("the held arguments are unreadable: {error}"))?;
        Ok(Some(Held { agent, arguments, last_handler_error, record_key }))
    }

    /// Record why the last approved run of `approval_id` failed.
    pub fn set_error(&self, approval_id: &str, detail: &str) {
        let _ = self
            .conn
            .lock()
            .unwrap()
            .execute("update held_requests set last_handler_error = ?2 where approval_id = ?1", params![approval_id, detail]);
    }

    /// The last failure recorded for `approval_id`, without reading its
    /// arguments back.
    pub fn last_error(&self, approval_id: &str) -> Option<String> {
        self.conn
            .lock()
            .unwrap()
            .query_row("select last_handler_error from held_requests where approval_id = ?1", params![approval_id], |row| row.get::<_, Option<String>>(0))
            .optional()
            .ok()
            .flatten()
            .flatten()
    }

    /// Hold the request held under `approval_id` under `next_id` too, as
    /// it was held: its next step waits for a reviewer
    /// (`docs/proposals/several-approvals-in-one-request.md`). A failure
    /// of the last run is not carried; the next step has not run.
    /// The kept files of the request go with it: the next step names
    /// them too.
    pub fn carry(&self, approval_id: &str, next_id: &str) -> Result<(), String> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|error| error.to_string())?;
        let copied = tx
            .execute(
                "insert or replace into held_requests (approval_id, agent, args_json, last_handler_error, created_ms, record_key)
                 select ?2, agent, args_json, null, created_ms, record_key from held_requests where approval_id = ?1",
                params![approval_id, next_id],
            )
            .map_err(|error| error.to_string())?;
        if copied != 1 {
            return Err(format!("no request is held for approval `{approval_id}`"));
        }
        tx.execute("delete from kept_uploads where approval_id = ?1", params![next_id]).map_err(|error| error.to_string())?;
        tx.execute(
            "insert into kept_uploads (approval_id, name) select ?2, name from kept_uploads where approval_id = ?1",
            params![approval_id, next_id],
        )
        .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())
    }

    /// Stop holding `approval_id`'s request: it ran, or it was denied.
    /// A kept file no other held request names is deleted.
    pub fn remove(&self, approval_id: &str) {
        let mut conn = self.conn.lock().unwrap();
        if let Ok(unnamed) = drop_request(&mut conn, approval_id) {
            delete_kept(&self.dir, &unnamed);
        }
    }

    /// Remove the kept files that no held request names and that were
    /// written more than an hour ago: left by a server that stopped
    /// between keeping a file and holding its request. A server calls it
    /// at start. The hour spares a file another server sharing the
    /// directory has kept and is about to name.
    pub fn sweep_kept(&self) {
        self.sweep_kept_older_than(SWEEP_GRACE);
    }

    fn sweep_kept_older_than(&self, grace: Duration) {
        let Some(kept) = KeptUploads::existing(&self.dir) else { return };
        let conn = self.conn.lock().unwrap();
        for name in kept.older_than(grace) {
            let named: Result<Option<i64>, _> =
                conn.query_row("select 1 from kept_uploads where name = ?1 limit 1", params![name], |row| row.get(0)).optional();
            if matches!(named, Ok(None)) {
                kept.delete(&name);
            }
        }
    }

    /// Forget the record under `key`, unless a held request names it: a
    /// request that ended without waiting for approval, or that joined the
    /// approval of the same request already waiting, never needs its own.
    pub fn drop_record(&self, key: &str) -> Result<(), String> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|error| error.to_string())?;
        drop_unnamed_record(&tx, key)?;
        tx.commit().map_err(|error| error.to_string())
    }

    /// Remove the records no held request names whose last call was
    /// written more than an hour ago: left by a server that stopped during
    /// a request's first run, before it was held. A server calls it at
    /// start. The hour spares a record another server sharing the
    /// directory is still writing.
    pub fn sweep_records(&self) {
        self.sweep_records_older_than(SWEEP_GRACE);
    }

    fn sweep_records_older_than(&self, grace: Duration) {
        let before = (crate::tracing::now_ms() as i64).saturating_sub(grace.as_millis() as i64);
        let _ = self.conn.lock().unwrap().execute(
            "delete from held_calls where record_key in (
                 select record_key from held_calls group by record_key having max(recorded_ms) < ?1
             ) and record_key not in (select record_key from held_requests where record_key is not null)",
            params![before],
        );
    }
}

/// A held request's record, on disk beside it: each call written as it
/// finishes, in a transaction of its own, so a run that stops partway
/// keeps every call that finished.
impl crate::held_record::CallRecordStore for HeldRequestStore {
    fn recorded(&self, key: &str) -> Result<std::collections::HashMap<String, serde_json::Value>, String> {
        let conn = self.conn.lock().unwrap();
        let mut query = conn.prepare("select label, result_json from held_calls where record_key = ?1").map_err(|error| error.to_string())?;
        let rows = query
            .query_map(params![key], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|error| error.to_string())?;
        let mut recorded = std::collections::HashMap::new();
        for row in rows {
            let (label, json) = row.map_err(|error| error.to_string())?;
            let result = serde_json::from_str(&json).map_err(|error| format!("a recorded call is unreadable: {error}"))?;
            recorded.insert(label, result);
        }
        Ok(recorded)
    }

    fn record(&self, key: &str, label: &str, result: &serde_json::Value) -> Result<(), String> {
        self.conn
            .lock()
            .unwrap()
            .execute(
                "insert or replace into held_calls (record_key, label, result_json, recorded_ms) values (?1, ?2, ?3, ?4)",
                params![key, label, result.to_string(), crate::tracing::now_ms() as i64],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// The record key `approval_id`'s held request names.
fn record_key_of(tx: &Transaction<'_>, approval_id: &str) -> Result<Option<String>, String> {
    tx.query_row("select record_key from held_requests where approval_id = ?1", params![approval_id], |row| row.get::<_, Option<String>>(0))
        .optional()
        .map(Option::flatten)
        .map_err(|error| error.to_string())
}

/// Delete the record under `key` when no held request names it any more.
fn drop_unnamed_record(tx: &Transaction<'_>, key: &str) -> Result<(), String> {
    tx.execute(
        "delete from held_calls where record_key = ?1 and not exists (select 1 from held_requests where record_key = ?1)",
        params![key],
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

/// The kept files `approval_id`'s request names.
fn names_of(tx: &Transaction<'_>, approval_id: &str) -> Result<Vec<String>, String> {
    let mut query = tx.prepare("select name from kept_uploads where approval_id = ?1").map_err(|error| error.to_string())?;
    let names = query
        .query_map(params![approval_id], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string());
    names
}

/// Of `names`, those no held request names any more.
fn no_longer_named(tx: &Transaction<'_>, names: Vec<String>) -> Result<Vec<String>, String> {
    let mut unnamed = Vec::new();
    for name in names {
        let named: Option<i64> = tx
            .query_row("select 1 from kept_uploads where name = ?1 limit 1", params![name], |row| row.get(0))
            .optional()
            .map_err(|error| error.to_string())?;
        if named.is_none() {
            unnamed.push(name);
        }
    }
    Ok(unnamed)
}

/// Delete `approval_id`'s held request and its names for kept files, and
/// give the kept files no held request names now.
fn drop_request(conn: &mut Connection, approval_id: &str) -> Result<Vec<String>, String> {
    let tx = conn.transaction().map_err(|error| error.to_string())?;
    let names = names_of(&tx, approval_id)?;
    let record = record_key_of(&tx, approval_id)?;
    tx.execute("delete from held_requests where approval_id = ?1", params![approval_id]).map_err(|error| error.to_string())?;
    tx.execute("delete from kept_uploads where approval_id = ?1", params![approval_id]).map_err(|error| error.to_string())?;
    // The record goes with the last step that names it.
    if let Some(record) = record {
        drop_unnamed_record(&tx, &record)?;
    }
    let unnamed = no_longer_named(&tx, names)?;
    tx.commit().map_err(|error| error.to_string())?;
    Ok(unnamed)
}

/// Delete the kept files `names` in the data directory `dir`. Deleted
/// after the rows naming them are gone, so a file is never missing while
/// a held request names it.
fn delete_kept(dir: &Path, names: &[String]) {
    if names.is_empty() {
        return;
    }
    if let Some(kept) = KeptUploads::existing(dir) {
        for name in names {
            kept.delete(name);
        }
    }
}

fn open_store(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|error| format!("open `{}`: {error}", path.display()))?;
    // Two runners serving the same request open the store at once. The
    // store is made, and brought up to date, by one of them at a time, in
    // one transaction: the one that waits finds it made, never half made.
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|error| format!("open `{}`: {error}", path.display()))?;
    conn.execute_batch("begin immediate").map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
    conn.execute_batch(
        "create table if not exists held_requests (
                 approval_id text primary key,
                 agent text not null,
                 args_json text not null,
                 last_handler_error text,
                 created_ms integer not null
             );
             create table if not exists kept_uploads (
                 approval_id text not null,
                 name text not null
             );
             create index if not exists kept_uploads_by_request on kept_uploads (approval_id);
             create index if not exists kept_uploads_by_name on kept_uploads (name);
             create table if not exists held_calls (
                 record_key text not null,
                 label text not null,
                 result_json text not null,
                 recorded_ms integer not null,
                 primary key (record_key, label)
             );",
    )
    .map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
    // A store written by a release that kept no record: its held requests
    // read with none, and run from their start as they did then.
    let has_record_key = conn
        .prepare("select 1 from pragma_table_info('held_requests') where name = 'record_key'")
        .and_then(|mut query| query.exists([]))
        .map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
    if !has_record_key {
        conn.execute_batch("alter table held_requests add column record_key text")
            .map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
    }
    conn.execute_batch("commit").map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
    Ok(conn)
}

/// Drop the request held for `approval_id`, when `corvid approvals deny`
/// or `expire` decides its approval outside a server: a decided approval
/// never runs, so its request is not kept. The store is the one beside
/// `approvals_store`; when there is none, nothing was held on disk.
pub fn forget(approvals_store: &Path, approval_id: &str) -> Result<(), String> {
    let Some(dir) = approvals_store.parent() else { return Ok(()) };
    let path = held_store_in(dir);
    if !path.exists() {
        return Ok(());
    }
    let unnamed = drop_request(&mut open_store(&path)?, approval_id).map_err(|error| format!("forget the held request `{approval_id}`: {error}"))?;
    delete_kept(dir, &unnamed);
    Ok(())
}

/// Why a value of `ty` cannot be written to the store, if it cannot. A
/// parameter that is an upload is held by its checksum
/// (`crate::kept_uploads`); an upload inside another value is refused by
/// name until a program needs it.
pub fn unstorable(ty: &Type) -> Option<&'static str> {
    if ty.mentions(&|ty| matches!(ty, Type::Secret)) {
        Some("a `Secret` is never written to the approval store")
    } else if matches!(ty, Type::Upload(_)) {
        None
    } else if ty.mentions(&|ty| matches!(ty, Type::Upload(_))) {
        Some("an upload inside another value is not kept beside the approval store yet; take the upload as a parameter of its own")
    } else {
        None
    }
}

/// Every approval-gated entry point whose request could not be held on
/// disk, as a sentence naming it and the parameter. A server refuses to
/// start with a data directory (and `corvid build` refuses the program)
/// while any is left, so a request is never queued for an approval it
/// could not survive a restart with. Both servers check with this one.
pub fn unholdable_entry_points(ir: &corvid_ir::IrFile) -> Vec<String> {
    let mut refusals = Vec::new();
    let mut check = |entry: String, agent: Option<&IrAgent>| {
        let Some(agent) = agent else { return };
        for param in &agent.params {
            if let Some(reason) = unstorable(&param.ty) {
                refusals.push(format!(
                    "{entry} can wait for approval, but its `{}` cannot be held across a restart: {reason}",
                    param.name
                ));
            }
        }
    };
    for action in ir.actions.iter().filter(|action| action.approval.is_some()) {
        check(format!("action `{}`", action.name), ir.agents.iter().find(|agent| agent.id == action.agent));
    }
    for server in &ir.servers {
        for route in server.routes.iter().filter(|route| route.approval_policy.is_some()) {
            check(
                format!("route `{} {}`", route.method.as_str(), route.path),
                ir.agents.iter().find(|agent| agent.name == route.handler_agent),
            );
        }
    }
    refusals
}

#[cfg(test)]
mod tests {

    /// Two processes that open a new store at the same moment, as two
    /// runners serving the same request do, both open it: the one that
    /// comes second finds the store made, never a half-made one.
    #[test]
    fn a_new_store_opened_at_once_from_many_places_opens_in_every_one() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("held_requests.sqlite");
            let start = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                let opened: Vec<_> = (0..8).map(|_| scope.spawn(|| {
                    start.wait();
                    open_store(&path).map(|_| ())
                })).collect();
                for opened in opened {
                    assert_eq!(opened.join().unwrap(), Ok(()));
                }
            });
        }
    }

    use super::*;

    #[test]
    fn a_secret_anywhere_or_an_upload_inside_another_value_cannot_be_held() {
        assert!(unstorable(&Type::Secret).is_some());
        assert!(unstorable(&Type::Option(Box::new(Type::Secret))).is_some());
        assert!(unstorable(&Type::List(Box::new(Type::Int))).is_none());
        assert!(unstorable(&Type::actor()).is_none(), "the caller is held and re-read");
        let upload = Type::Upload(Box::new(Type::Bytes));
        assert_eq!(unstorable(&upload), None, "an upload parameter is held by its checksum");
        assert!(unstorable(&Type::Option(Box::new(upload))).is_some(), "an upload inside another value is refused by name");
    }

    fn kept_upload(dir: &Path, content: &[u8]) -> serde_json::Value {
        let record = serde_json::json!({ "filename": "claim.pdf", "content_type": "application/pdf", "size": content.len(), "bytes": "" });
        KeptUploads::open(dir).unwrap().keep(&record, crate::kept_uploads::Content::Bytes(content)).unwrap()
    }

    fn kept_path(dir: &Path, held: &serde_json::Value) -> PathBuf {
        dir.join(crate::kept_uploads::KEPT_DIR).join(kept_name(held).unwrap())
    }

    #[test]
    fn a_kept_file_is_deleted_when_its_request_is_decided_and_kept_while_a_step_still_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        let held = kept_upload(dir.path(), b"hello");
        let path = kept_path(dir.path(), &held);
        store.hold("first", "file_claim", vec![held.clone()]).unwrap();
        store.carry("first", "second").unwrap();
        store.remove("first");
        assert!(path.exists(), "the next step still names the file");
        store.remove("second");
        assert!(!path.exists(), "decided: nothing names the file");

        let denied = kept_upload(dir.path(), b"hello");
        let path = kept_path(dir.path(), &denied);
        store.hold("third", "file_claim", vec![denied]).unwrap();
        forget(&dir.path().join("approvals.sqlite"), "third").unwrap();
        assert!(!path.exists(), "denied outside a server: the file goes with the request");
    }

    #[test]
    fn a_request_held_again_under_its_id_drops_the_file_it_held_before() {
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        let before = kept_upload(dir.path(), b"one");
        let after = kept_upload(dir.path(), b"two");
        store.hold("a", "file_claim", vec![before.clone()]).unwrap();
        store.hold("a", "file_claim", vec![after.clone()]).unwrap();
        assert!(!kept_path(dir.path(), &before).exists());
        assert!(kept_path(dir.path(), &after).exists());
    }

    #[test]
    fn the_start_sweep_spares_a_new_file_and_one_a_request_names_and_removes_an_old_unnamed_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        let named = kept_upload(dir.path(), b"named");
        store.hold("a", "file_claim", vec![named.clone()]).unwrap();
        let unnamed = kept_upload(dir.path(), b"about to be named");
        // Within the hour, a file no row names yet is another server's,
        // between keeping it and holding its request.
        store.sweep_kept();
        assert!(kept_path(dir.path(), &unnamed).exists(), "a new file is spared");
        // Past the grace, it was left by a server that stopped.
        store.sweep_kept_older_than(Duration::ZERO);
        assert!(!kept_path(dir.path(), &unnamed).exists(), "an old unnamed file is removed");
        assert!(kept_path(dir.path(), &named).exists(), "a file a request names is never swept");
    }

    #[test]
    fn a_held_request_is_read_back_as_it_was_written_until_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        assert_eq!(store.get("a").unwrap(), None);
        let arguments = vec![serde_json::json!(7), serde_json::json!({ "reason": "charged twice" })];
        store.hold("a", "close_as_refunded", arguments.clone()).unwrap();
        store.set_error("a", "the helpdesk did not answer");
        let held = Held { agent: "close_as_refunded".into(), arguments, last_handler_error: Some("the helpdesk did not answer".into()), record_key: None };
        // Another server opening the same directory reads the same request.
        assert_eq!(HeldRequestStore::open(dir.path()).unwrap().get("a").unwrap(), Some(held));
        assert_eq!(store.last_error("a").as_deref(), Some("the helpdesk did not answer"));
        forget(&dir.path().join("approvals.sqlite"), "a").unwrap();
        assert_eq!(store.get("a").unwrap(), None);
    }

    #[test]
    fn a_request_s_record_is_kept_on_disk_carried_to_its_next_step_and_dropped_with_its_last() {
        use crate::held_record::CallRecordStore;
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        store.record("k", "call/tool/x/1", &serde_json::json!("charged")).unwrap();
        store.hold_with_record("a", "pay_out", vec![serde_json::json!(4)], Some("k")).unwrap();
        // Another process reads the same record.
        let reopened = HeldRequestStore::open(dir.path()).unwrap();
        assert_eq!(reopened.get("a").unwrap().unwrap().record_key.as_deref(), Some("k"));
        assert_eq!(reopened.recorded("k").unwrap().get("call/tool/x/1"), Some(&serde_json::json!("charged")));
        store.carry("a", "a-step-2").unwrap();
        assert_eq!(store.get("a-step-2").unwrap().unwrap().record_key.as_deref(), Some("k"), "the next step reads the same record");
        store.remove("a");
        assert_eq!(store.recorded("k").unwrap().len(), 1, "kept while a step names it");
        store.drop_record("k").unwrap();
        assert_eq!(store.recorded("k").unwrap().len(), 1, "a record a held request names is never dropped");
        store.remove("a-step-2");
        assert!(store.recorded("k").unwrap().is_empty(), "gone with the last step that names it");
    }

    #[test]
    fn a_record_no_request_names_is_dropped_or_swept() {
        use crate::held_record::CallRecordStore;
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        store.record("joined", "call/tool/x/1", &serde_json::json!(1)).unwrap();
        store.drop_record("joined").unwrap();
        assert!(store.recorded("joined").unwrap().is_empty(), "a request that joined another's approval keeps no record");
        store.record("left", "call/tool/x/1", &serde_json::json!(1)).unwrap();
        store.record("named", "call/tool/x/1", &serde_json::json!(1)).unwrap();
        store.hold_with_record("a", "pay_out", vec![], Some("named")).unwrap();
        store.sweep_records();
        assert_eq!(store.recorded("left").unwrap().len(), 1, "a record younger than an hour is spared");
        store.sweep_records_older_than(Duration::ZERO);
        assert!(store.recorded("left").unwrap().is_empty(), "an old record no request names is swept");
        assert_eq!(store.recorded("named").unwrap().len(), 1, "a record a request names is never swept");
    }

    #[test]
    fn a_store_written_before_records_reads_its_requests_with_none() {
        let dir = tempfile::tempdir().unwrap();
        let old = Connection::open(held_store_in(dir.path())).unwrap();
        old.execute_batch(
            "create table held_requests (approval_id text primary key, agent text not null, args_json text not null, last_handler_error text, created_ms integer not null);
             insert into held_requests values ('a', 'pay_out', '[4]', null, 1);",
        )
        .unwrap();
        drop(old);
        let held = HeldRequestStore::open(dir.path()).unwrap().get("a").unwrap().unwrap();
        assert_eq!(held.record_key, None, "it runs from its start, as it did when it was held");
        assert_eq!(held.arguments, vec![serde_json::json!(4)]);
    }
}
