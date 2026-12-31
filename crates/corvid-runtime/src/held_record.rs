//! The record of what a request held for approval did, so that each
//! approval's run does it once
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! A held request runs again from its start on each approval. Bound to
//! its record, every model call, tool call and table operation the run
//! makes is looked up by the same label a durable job's journal uses
//! (`call/<kind>/<fingerprint>/<occurrence>`, `runtime/job_journal.rs`):
//!
//! - **Before the last approved step** every call must be in the record,
//!   and is served from it: nothing done when the request was asked, or on
//!   an earlier step's run, is done again. A call the record does not hold
//!   is not made: the run stops with
//!   [`RuntimeError::WorkBeforeApprovalChanged`], and the approver notes it
//!   ([`GrantedApprover::refuse_changed_work`]), so the reviewer is told and
//!   the approval stays pending.
//!
//!   One exception: a read of a table this request never wrote runs live.
//!   It is the request's check, and reading it fresh is how the run sees
//!   that data changed since the reviewer looked: it then reaches its
//!   `approve` with other values (`409 approval_changed`), or no longer
//!   reaches it, as before. A read of a table the request did write is
//!   served, because run again it would see the request's own write and
//!   take another path than the one the reviewer was shown. The fresh read
//!   takes its place in the record: the same read after the `approve` is
//!   the next one, made then, and a later step's run is served what this
//!   run went on from.
//! - **After it**, and on the first run, before any approval, calls run
//!   and each result is written to the record as the call finishes, so a
//!   run that stops partway and runs again repeats only what did not
//!   finish.
//!
//! Only a successful result is written; a call that failed is called
//! again. A secret read and a random token are never written, as the
//! journal never writes them. Where the record is kept is the server's:
//! [`CallRecordStore`], which `crate::held_requests` gives on disk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::errors::RuntimeError;
use crate::granted_approval::GrantedApprover;

/// The trace's host event for a call an approval's run was served from
/// the request's record instead of making: `{"call": "`Ledger.add`"}`.
pub const SERVED_EVENT: &str = "approval.served_from_record";

/// The table operations that write, as their recorded names end
/// (`table:<Table>.<op>`).
pub const TABLE_WRITES: [&str; 4] = ["insert", "add", "save", "delete"];

/// Where a held request's record is kept, under its key.
pub trait CallRecordStore: Send + Sync {
    /// Every call result recorded under `key`, by label.
    fn recorded(&self, key: &str) -> Result<HashMap<String, Value>, String>;
    /// Write one call's result under `key`, now, before the run goes on.
    fn record(&self, key: &str, label: &str, result: &Value) -> Result<(), String>;
}

/// One run's binding to its held request's record. Shared by the clones
/// of the run's `Runtime`.
pub struct HeldRecord {
    store: Arc<dyn CallRecordStore>,
    key: String,
    /// The approver of an approval's run, which knows whether the run is
    /// still before its last approved step. `None` on the first run.
    granted: Option<Arc<GrantedApprover>>,
    recorded: Mutex<Option<HashMap<String, Value>>>,
    counts: Mutex<HashMap<String, u64>>,
}

/// What the record says of one call.
pub enum Looked {
    /// Made before: use this result.
    Served(Value),
    /// Make it, then record it under this label.
    Record(String),
}

impl HeldRecord {
    /// The record of a request's first run, under the fresh `key`: every
    /// call runs and is recorded.
    pub fn first_run(store: Arc<dyn CallRecordStore>, key: impl Into<String>) -> Self {
        Self::new(store, key.into(), None)
    }

    /// The record an approval's run reads and adds to: served before the
    /// last step `granted` approves, recorded after it.
    pub fn approved_run(store: Arc<dyn CallRecordStore>, key: impl Into<String>, granted: Arc<GrantedApprover>) -> Self {
        Self::new(store, key.into(), Some(granted))
    }

    fn new(store: Arc<dyn CallRecordStore>, key: String, granted: Option<Arc<GrantedApprover>>) -> Self {
        Self { store, key, granted, recorded: Mutex::new(None), counts: Mutex::default() }
    }

    /// The key the record is kept under.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Look up the call `kind` named by `identity`; `call` names it for a
    /// person when it is refused.
    pub fn look_up(&self, kind: &str, identity: &Value, call: &str) -> Result<Looked, RuntimeError> {
        let crate::runtime::CallLabel { label, earlier } = crate::runtime::call_label(&self.counts, kind, &fingerprint_form(identity));
        if let Some(result) = self.recorded_result(&label)? {
            return Ok(Looked::Served(result));
        }
        if let Some(result) = earlier.map(|earlier| self.recorded_result(&earlier)).transpose()?.flatten() {
            return Ok(Looked::Served(result));
        }
        if let Some(granted) = self.granted.as_ref().filter(|granted| granted.before_last_step()) {
            granted.refuse_changed_work(call.to_string());
            return Err(RuntimeError::WorkBeforeApprovalChanged { call: call.to_string() });
        }
        Ok(Looked::Record(label))
    }

    /// The label of a call that is made whether or not the record holds it.
    /// It is counted as [`Self::look_up`] counts one, so the next identical
    /// call is the next, and not taken for this one.
    pub fn place_of(&self, kind: &str, identity: &Value) -> String {
        crate::runtime::call_label(&self.counts, kind, &fingerprint_form(identity)).label
    }

    /// Whether this is an approval's run still before its last approved
    /// step, where every call is served from the record.
    pub fn before_last_step(&self) -> bool {
        self.granted.as_ref().is_some_and(|granted| granted.before_last_step())
    }

    /// Whether the record holds a write to `table` (`insert`, `add`,
    /// `save` or `delete`) that this request made on an earlier run.
    pub fn wrote_table(&self, table: &str) -> Result<bool, RuntimeError> {
        self.recorded_result("")?;
        let recorded = self.recorded.lock().unwrap();
        let prefix = format!("call/table:{table}.");
        Ok(recorded.as_ref().is_some_and(|recorded| {
            recorded
                .keys()
                .filter_map(|label| label.strip_prefix(&prefix))
                .any(|rest| TABLE_WRITES.contains(&rest.split('/').next().unwrap_or_default()))
        }))
    }

    /// Write a call's result under the label [`Self::look_up`] gave.
    pub fn record(&self, label: &str, result: &Value) -> Result<(), RuntimeError> {
        self.store.record(&self.key, label, result).map_err(|error| RuntimeError::Other(format!("the approval's record could not be written: {error}")))?;
        if let Some(recorded) = self.recorded.lock().unwrap().as_mut() {
            recorded.insert(label.to_string(), result.clone());
        }
        Ok(())
    }

    pub(crate) fn recorded_result(&self, label: &str) -> Result<Option<Value>, RuntimeError> {
        let mut recorded = self.recorded.lock().unwrap();
        if recorded.is_none() {
            let read = self.store.recorded(&self.key).map_err(|error| RuntimeError::Other(format!("the approval's record could not be read: {error}")))?;
            *recorded = Some(read);
        }
        Ok(recorded.as_ref().and_then(|recorded| recorded.get(label).cloned()))
    }
}

/// A call's identity as its label fingerprints it: an upload anywhere in
/// it in its recording form (name, media type, size and SHA-256), never
/// its content. A call's arguments are written in the form every record
/// of the call holds, which already gives an upload as its recording form
/// on both engines (a built server's held upload by its kept file's
/// digest, `ffi_bridge/typed_json.rs`); an upload that arrives with its
/// content is put in the same form here, so the same call fingerprints
/// alike on the first run and on the approval's run whichever way it was
/// written.
pub fn fingerprint_form(identity: &Value) -> Value {
    match identity {
        Value::Object(fields) => {
            if let Some(recording) = upload_recording_form(fields) {
                return recording;
            }
            Value::Object(fields.iter().map(|(name, value)| (name.clone(), fingerprint_form(value))).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(fingerprint_form).collect()),
        other => other.clone(),
    }
}

/// An upload's record (`filename`, `content_type`, `size`, `bytes`) in the
/// form a trace records it: the first three, then the SHA-256 of its
/// content. `None` for anything that is not an upload's record.
fn upload_recording_form(fields: &serde_json::Map<String, Value>) -> Option<Value> {
    let [filename, content_type, size, bytes] = corvid_types::UPLOAD_FIELDS;
    if fields.len() != 4 || ![filename, content_type, size, bytes].iter().all(|field| fields.contains_key(*field)) {
        return None;
    }
    let content = fields.get(bytes)?.as_str()?;
    let digest = corvid_crypto::Bytes::from_base64_url(content).ok().map(|bytes| crate::upload_reading::upload_sha256_hex(&bytes))?;
    let mut recording = serde_json::Map::new();
    for field in [filename, content_type, size] {
        recording.insert(field.to_string(), fields.get(field).cloned().unwrap_or(Value::Null));
    }
    recording.insert("sha256".to_string(), Value::String(digest));
    Some(Value::Object(recording))
}

/// A record kept in memory, for a server without a data directory, whose
/// held requests are in memory too.
#[derive(Default)]
pub struct RecordsInMemory {
    records: Mutex<HashMap<String, HashMap<String, Value>>>,
}

impl RecordsInMemory {
    /// Forget the record under `key`.
    pub fn drop_record(&self, key: &str) {
        self.records.lock().unwrap().remove(key);
    }
}

impl CallRecordStore for RecordsInMemory {
    fn recorded(&self, key: &str) -> Result<HashMap<String, Value>, String> {
        Ok(self.records.lock().unwrap().get(key).cloned().unwrap_or_default())
    }

    fn record(&self, key: &str, label: &str, result: &Value) -> Result<(), String> {
        self.records.lock().unwrap().entry(key.to_string()).or_default().insert(label.to_string(), result.clone());
        Ok(())
    }
}

/// A fresh key for a request's record, which no other request, in this
/// process or another sharing the data directory, is given: the process,
/// the time to the nanosecond, and a count within the process.
pub fn fresh_key() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now_ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or(0);
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("record-{}-{now_ns}-{seq}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn granted(steps: usize) -> Arc<GrantedApprover> {
        Arc::new(GrantedApprover::steps((0..steps).map(|step| (format!("Step{step}"), vec![])).collect(), "next".into()))
    }

    #[test]
    fn the_first_run_records_every_call_and_a_later_run_is_served_it() {
        let store = Arc::new(RecordsInMemory::default());
        let first = HeldRecord::first_run(store.clone(), "k");
        let Looked::Record(label) = first.look_up("tool", &json!({"tool": "charge", "args": [5]}), "`charge`").unwrap() else { panic!("a first run records") };
        first.record(&label, &json!("charged")).unwrap();

        let approved = HeldRecord::approved_run(store, "k", granted(1));
        match approved.look_up("tool", &json!({"tool": "charge", "args": [5]}), "`charge`").unwrap() {
            Looked::Served(result) => assert_eq!(result, json!("charged")),
            Looked::Record(_) => panic!("the call made when the request was asked is served"),
        }
    }

    #[test]
    fn a_call_the_record_does_not_hold_is_refused_before_the_last_step() {
        let store = Arc::new(RecordsInMemory::default());
        let grant = granted(1);
        let approved = HeldRecord::approved_run(store, "k", grant.clone());
        let refused = approved.look_up("tool", &json!({"tool": "charge", "args": [6]}), "`charge`");
        assert!(matches!(refused, Err(RuntimeError::WorkBeforeApprovalChanged { ref call }) if call == "`charge`"), "{:?}", refused.err());
        assert_eq!(grant.work_changed().as_deref(), Some("`charge`"), "the approver is told, so the reviewer is");
    }

    #[test]
    fn after_the_last_step_a_new_call_is_recorded() {
        let store = Arc::new(RecordsInMemory::default());
        let grant = Arc::new(GrantedApprover::steps(vec![], "next".into()));
        let approved = HeldRecord::approved_run(store, "k", grant);
        assert!(matches!(approved.look_up("tool", &json!({"tool": "charge", "args": [6]}), "`charge`").unwrap(), Looked::Record(_)));
    }

    /// A read made fresh before the approved step is counted, so the same
    /// read after the step is not answered with what was read when asked.
    #[test]
    fn a_read_made_fresh_is_not_served_to_the_next_one() {
        let store = Arc::new(RecordsInMemory::default());
        let read = json!({"tool": "table:Account.get", "args": [1]});
        let first = HeldRecord::first_run(store.clone(), "k");
        let Looked::Record(asked) = first.look_up("table:Account.get", &read, "`Account.get`").unwrap() else { panic!("a first run records") };
        first.record(&asked, &json!("open")).unwrap();

        let approved = HeldRecord::approved_run(store, "k", Arc::new(GrantedApprover::steps(vec![], "next".into())));
        assert_eq!(approved.place_of("table:Account.get", &read), asked, "it takes the place of the read made when asked");
        assert!(matches!(approved.look_up("table:Account.get", &read, "`Account.get`").unwrap(), Looked::Record(ref next) if *next != asked));
    }

    #[test]
    fn the_record_says_which_tables_the_request_wrote() {
        let store = Arc::new(RecordsInMemory::default());
        let first = HeldRecord::first_run(store.clone(), "k");
        for (kind, args) in [("table:Ticket.get", json!([1])), ("table:Ledger.add", json!(["asked"]))] {
            let Looked::Record(label) = first.look_up(kind, &json!({"tool": kind, "args": args}), kind).unwrap() else { panic!() };
            first.record(&label, &json!(null)).unwrap();
        }
        let approved = HeldRecord::approved_run(store, "k", granted(1));
        assert!(approved.before_last_step());
        assert!(approved.wrote_table("Ledger").unwrap(), "an `add` is a write");
        assert!(!approved.wrote_table("Ticket").unwrap(), "a `get` is not");
        assert!(!approved.wrote_table("Led").unwrap(), "a table is named whole");
    }

    #[test]
    fn an_upload_fingerprints_by_its_recording_form_never_its_content() {
        let content = corvid_crypto::Bytes::from(b"claim".to_vec());
        let sha256 = crate::upload_reading::upload_sha256_hex(&content);
        let with_bytes = json!({"tool": "file", "args": [{"filename": "a.pdf", "content_type": "application/pdf", "size": 5, "bytes": content.to_base64_url()}]});
        let recorded = json!({"tool": "file", "args": [{"filename": "a.pdf", "content_type": "application/pdf", "size": 5, "sha256": sha256}]});
        assert_eq!(fingerprint_form(&with_bytes), recorded, "an upload with its content reads as its recording form");
        assert_eq!(fingerprint_form(&recorded), recorded, "one in its recording form is as it is");
        let other = json!({"tool": "file", "args": [{"filename": "a.pdf", "content_type": "application/pdf", "size": 5, "bytes": corvid_crypto::Bytes::from(b"other".to_vec()).to_base64_url()}]});
        assert_ne!(fingerprint_form(&other), recorded, "other content is another call");
    }
}
