//! Requests held for approval (durable held requests HR-1,
//! `docs/proposals/durable-held-requests.md`).
//!
//! When a request reaches `approve`, its approval is queued and the request
//! itself, its agent and arguments, is held here until a reviewer decides.
//! With a serve data directory the held request is written beside the
//! approval queue as each argument's lossless encoding
//! (`corvid_vm::value_to_json`), and read back against the agent's current
//! parameter types, so an approval decided after a restart still runs the
//! request it approved. Without one it stays in memory, as the approval
//! queue does, an upload as it arrived.
//!
//! An upload is held by its checksum
//! (`docs/proposals/an-approval-holds-an-upload-by-its-checksum.md`): its
//! file is kept in `kept_uploads/` beside the store and the held argument
//! names it, through `corvid_runtime::kept_uploads`, the code a built
//! server holds one with. The approved run reads the file back only once
//! its SHA-256 is the held one.
//!
//! The store itself, and what cannot be held in it, are
//! `corvid_runtime::held_requests`, which every Corvid server uses. This
//! file turns the interpreter's values into what is stored, and back.

use std::collections::HashMap;
<<<<<<< HEAD
use std::path::{Path, PathBuf};
use std::sync::Mutex;
=======
use std::path::Path;
use std::sync::{Arc, Mutex};
>>>>>>> origin/main

use corvid_ir::{IrAgent, IrType};
use corvid_resolve::DefId;
use corvid_runtime::held_record::{CallRecordStore, RecordsInMemory};
use corvid_runtime::held_requests::{unstorable, HeldRequestStore};
<<<<<<< HEAD
use corvid_runtime::held_upload::HeldUpload;
use corvid_runtime::kept_uploads::{self, Content, KeptUploads, GONE_OR_CHANGED};
use corvid_runtime::upload_reading::UploadContent;
use corvid_types::Type;
=======
>>>>>>> origin/main
use corvid_vm::Value;

use super::upload_body::{upload_value, HELD_FILE_FIELD};

pub(crate) use corvid_runtime::held_requests::{forget, unholdable_entry_points};

/// One request held for its approval.
#[derive(Clone, Debug)]
pub(super) struct HeldRequest {
    pub agent: String,
    pub args: Vec<Value>,
    /// Each upload held by its checksum, by its argument's place, as it is
    /// held: read back from its kept file, once its SHA-256 is checked,
    /// when the approved run starts ([`HeldRequests::with_kept_files`]).
    /// Until then its argument is the upload with no content.
    pub kept: Vec<(usize, serde_json::Value)>,
    /// The public sentence of the last failed approved run, for a reviewer
    /// reading why the approval is still pending.
    pub last_handler_error: Option<String>,
    /// The key of what the request did, recorded call by call
    /// (`corvid_runtime::held_record`); `None` when it was held by a
    /// release that kept no record.
    pub record_key: Option<String>,
}

/// Why a request could not be held.
#[derive(Debug)]
pub(super) enum CannotHold {
    /// This parameter's value cannot be written to the store faithfully.
    Parameter { name: String, reason: &'static str },
    /// The store failed.
    Store(String),
}

impl std::fmt::Display for CannotHold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CannotHold::Parameter { name, reason } => write!(f, "`{name}` cannot be held: {reason}"),
            CannotHold::Store(error) => write!(f, "the held-request store failed: {error}"),
        }
    }
}

/// Why a held request could not be read back: the runtime's, which every
/// server's decision answers from.
pub(super) use corvid_runtime::approval_decisions::CannotRestore;

pub(super) struct HeldRequests {
    memory: Mutex<HashMap<String, HeldRequest>>,
<<<<<<< HEAD
    disk: Option<(HeldRequestStore, PathBuf)>,
=======
    /// The records of requests held in memory.
    memory_records: Arc<RecordsInMemory>,
    disk: Option<Arc<HeldRequestStore>>,
>>>>>>> origin/main
}

impl HeldRequests {
    pub(super) fn in_memory() -> Self {
        Self { memory: Mutex::default(), memory_records: Arc::default(), disk: None }
    }

<<<<<<< HEAD
    /// The store in `dir`, beside the approval queue. A kept file that no
    /// held request names, left by a server that stopped between keeping
    /// it and holding its request, is removed once it is an hour old.
    pub(super) fn open(dir: &Path) -> Result<Self, String> {
        let store = HeldRequestStore::open(dir)?;
        store.sweep_kept();
        Ok(Self { memory: Mutex::default(), disk: Some((store, dir.to_path_buf())) })
    }

    /// Hold `args` for `agent` under `approval_id`. An upload's file is
    /// kept before the row naming it is written, and deleted again if the
    /// row cannot be.
    pub(super) fn hold(&self, approval_id: &str, agent: &IrAgent, args: &[Value]) -> Result<(), CannotHold> {
        let Some((disk, dir)) = &self.disk else {
            self.memory.lock().unwrap().insert(
                approval_id.to_string(),
                HeldRequest { agent: agent.name.clone(), args: args.to_vec(), kept: Vec::new(), last_handler_error: None },
=======
    /// The store in `dir`, beside the approval queue. Records a server
    /// that stopped during a request's first run left behind are swept.
    pub(super) fn open(dir: &Path) -> Result<Self, String> {
        let disk = HeldRequestStore::open(dir)?;
        disk.sweep_records();
        Ok(Self { memory: Mutex::default(), memory_records: Arc::default(), disk: Some(Arc::new(disk)) })
    }

    /// Where the records of what held requests did are kept: beside them.
    pub(super) fn call_records(&self) -> Arc<dyn CallRecordStore> {
        match &self.disk {
            Some(disk) => disk.clone() as Arc<dyn CallRecordStore>,
            None => self.memory_records.clone(),
        }
    }

    /// Forget the record under `key`, unless a held request names it.
    pub(super) fn drop_record(&self, key: &str) {
        match &self.disk {
            Some(disk) => {
                if let Err(error) = disk.drop_record(key) {
                    eprintln!("corvid serve: could not drop a request's record: {error}");
                }
            }
            None => {
                let named = self.memory.lock().unwrap().values().any(|held| held.record_key.as_deref() == Some(key));
                if !named {
                    self.memory_records.drop_record(key);
                }
            }
        }
    }

    /// Hold `args` for `agent` under `approval_id`, with the key its first
    /// run recorded its calls under.
    pub(super) fn hold(&self, approval_id: &str, agent: &IrAgent, args: &[Value], record_key: Option<&str>) -> Result<(), CannotHold> {
        let Some(disk) = &self.disk else {
            self.memory.lock().unwrap().insert(
                approval_id.to_string(),
                HeldRequest { agent: agent.name.clone(), args: args.to_vec(), last_handler_error: None, record_key: record_key.map(str::to_string) },
>>>>>>> origin/main
            );
            return Ok(());
        };
        for param in &agent.params {
            if let Some(reason) = unstorable(&param.ty) {
                return Err(CannotHold::Parameter { name: param.name.clone(), reason });
            }
        }
<<<<<<< HEAD
        let takes_an_upload = agent.params.iter().any(|param| matches!(param.ty, Type::Upload(_)));
        let kept = if takes_an_upload { Some(KeptUploads::open(dir).map_err(CannotHold::Store)?) } else { None };
        let mut encoded = Vec::with_capacity(args.len());
        for (param, arg) in agent.params.iter().zip(args) {
            let Some(folder) = kept.as_ref().filter(|_| matches!(param.ty, Type::Upload(_))) else {
                encoded.push(corvid_vm::value_to_json(arg));
                continue;
            };
            match keep_upload(folder, arg) {
                Ok(held) => encoded.push(held),
                Err(error) => {
                    delete_kept(kept.as_ref(), &encoded);
                    return Err(CannotHold::Store(error));
                }
            }
        }
        disk.hold(approval_id, &agent.name, encoded.clone()).map_err(|error| {
            delete_kept(kept.as_ref(), &encoded);
            CannotHold::Store(error)
        })
=======
        let encoded: Vec<serde_json::Value> = args.iter().map(corvid_vm::value_to_json).collect();
        disk.hold_with_record(approval_id, &agent.name, encoded, record_key).map_err(CannotHold::Store)
>>>>>>> origin/main
    }

    /// The request held under `approval_id`, its arguments read back
    /// against `agents`' current parameter types. `None` when none is held.
    /// A held upload's file is not read here: the approved run reads it
    /// ([`HeldRequests::with_kept_files`]).
    pub(super) fn get(
        &self,
        approval_id: &str,
        agents: &[IrAgent],
        types: &[IrType],
    ) -> Option<Result<HeldRequest, CannotRestore>> {
        let Some((disk, _)) = &self.disk else {
            return self.memory.lock().unwrap().get(approval_id).cloned().map(Ok);
        };
        let held = match disk.get(approval_id) {
            Ok(held) => held?,
            Err(error) => return Some(Err(CannotRestore::Store(error))),
        };
        Some(restore(&held.agent, held.arguments, agents, types).map(|(args, kept)| HeldRequest {
            agent: held.agent,
            args,
            kept,
            last_handler_error: held.last_handler_error,
            record_key: held.record_key,
        }))
    }

    /// `args` as the approved run is given them: each upload held by its
    /// checksum (`kept`) read back from its kept file, held on disk for
    /// the run and read only when the program asks for it, once the file's
    /// SHA-256 is the held one. A missing or changed file is refused with
    /// the shared sentence (`kept_uploads::GONE_OR_CHANGED`), and the run
    /// never goes ahead on other bytes.
    pub(super) fn with_kept_files(&self, mut args: Vec<Value>, kept: &[(usize, serde_json::Value)]) -> Result<Vec<Value>, String> {
        if kept.is_empty() {
            return Ok(args);
        }
        let (_, dir) = self.disk.as_ref().ok_or_else(|| GONE_OR_CHANGED.to_string())?;
        let (records, files) = kept_uploads::read_back_all(dir, kept.iter().map(|(_, held)| held.clone()).collect())?;
        for (((place, _), record), file) in kept.iter().zip(records).zip(files) {
            let (filename, content_type, size) = upload_fields(&record).ok_or_else(|| GONE_OR_CHANGED.to_string())?;
            let slot = args.get_mut(*place).ok_or_else(|| GONE_OR_CHANGED.to_string())?;
            *slot = upload_value(filename, content_type, size, UploadContent::Held(HeldUpload::kept(file)));
        }
        Ok(args)
    }

    /// Whether a request is already held under `approval_id`: a request
    /// asked again joins the approval of the one that waits, and the
    /// request held there stays as it was.
    pub(super) fn is_held(&self, approval_id: &str) -> bool {
        match &self.disk {
            None => self.memory.lock().unwrap().contains_key(approval_id),
            Some((disk, _)) => matches!(disk.get(approval_id), Ok(Some(_))),
        }
    }

    /// Record why the last approved run of `approval_id` failed.
    pub(super) fn set_error(&self, approval_id: &str, detail: &str) {
        match &self.disk {
            None => {
                if let Some(held) = self.memory.lock().unwrap().get_mut(approval_id) {
                    held.last_handler_error = Some(detail.to_string());
                }
            }
            Some((disk, _)) => disk.set_error(approval_id, detail),
        }
    }

    /// Hold the request held under `approval_id` under `next_id` too, for
    /// the request's next step (`HeldRequestStore::carry`).
    pub(super) fn carry(&self, approval_id: &str, next_id: &str) -> Result<(), String> {
        match &self.disk {
            None => {
                let mut memory = self.memory.lock().unwrap();
                let held = memory.get(approval_id).cloned().ok_or_else(|| format!("no request is held for approval `{approval_id}`"))?;
                memory.insert(next_id.to_string(), HeldRequest { last_handler_error: None, ..held });
                Ok(())
            }
            Some((disk, _)) => disk.carry(approval_id, next_id),
        }
    }

    /// The last failure recorded for `approval_id`, without reading its
    /// arguments back.
    pub(super) fn last_error(&self, approval_id: &str) -> Option<String> {
        match &self.disk {
            None => self.memory.lock().unwrap().get(approval_id).and_then(|held| held.last_handler_error.clone()),
            Some((disk, _)) => disk.last_error(approval_id),
        }
    }

    /// Stop holding `approval_id`'s request: it ran, or it was denied. The
    /// store deletes a kept file no held request names any more.
    pub(super) fn remove(&self, approval_id: &str) {
        match &self.disk {
            None => {
                let removed = self.memory.lock().unwrap().remove(approval_id);
                // The record goes with the last step that names it.
                if let Some(key) = removed.and_then(|held| held.record_key) {
                    self.drop_record(&key);
                }
            }
            Some((disk, _)) => disk.remove(approval_id),
        }
    }
}

/// Keep the content of the upload `upload` in `folder`, and give its held
/// form: its recording form and the kept file's name
/// (`corvid_runtime::kept_uploads`). A file held on disk is moved in with
/// the SHA-256 computed while it arrived.
fn keep_upload(folder: &KeptUploads, upload: &Value) -> Result<serde_json::Value, String> {
    let Value::Struct(record) = upload else { return Err("an upload argument is not an upload".to_string()) };
    let [_, _, _, bytes] = corvid_types::UPLOAD_FIELDS;
    let described = described(record);
    match (record.get_field(bytes), record.get_field(HELD_FILE_FIELD)) {
        (Some(Value::Bytes(content)), _) => folder.keep(&described, Content::Bytes(content.as_slice())),
        (_, Some(Value::HeldUpload(file))) => folder.keep(&described, Content::File { path: file.path(), sha256: file.sha256_hex() }),
        _ => Err("an upload argument has no content".to_string()),
    }
}

/// The name, media type and size of the upload `record`, as its public
/// JSON writes them, without its content.
fn described(record: &corvid_vm::StructValue) -> serde_json::Value {
    let [filename, content_type, size, _] = corvid_types::UPLOAD_FIELDS;
    let mut fields = serde_json::Map::new();
    for field in [filename, content_type, size] {
        fields.insert(field.to_string(), record.get_field(field).map(|value| corvid_vm::value_to_json(&value)).unwrap_or_default());
    }
    serde_json::Value::Object(fields)
}

/// A request's arguments as its identity names them
/// (`corvid_runtime::queue_approver::request_identity`): each in its
/// lossless encoding, an upload as its recording form
/// (`corvid_runtime::kept_uploads::recording_form`), the form a built
/// server names one by, so a file's bytes never reach the approval store.
pub(super) fn identity_input(args: &[Value]) -> Vec<serde_json::Value> {
    args.iter()
        .map(|arg| match arg {
            Value::Struct(record) if record.type_name() == "Upload" => {
                let described = described(record);
                kept_uploads::recording_form(&described, &corvid_vm::upload::upload_sha256_hex(record)).unwrap_or(described)
            }
            other => corvid_vm::value_to_json(other),
        })
        .collect()
}

/// Delete the files kept for the held arguments `encoded`, when the
/// request naming them could not be held.
fn delete_kept(folder: Option<&KeptUploads>, encoded: &[serde_json::Value]) {
    if let Some(folder) = folder {
        encoded.iter().filter_map(kept_uploads::kept_name).for_each(|name| folder.delete(name));
    }
}

/// The name, media type and size of the upload record `record`.
fn upload_fields(record: &serde_json::Value) -> Option<(&str, &str, u64)> {
    let [filename, content_type, size, _] = corvid_types::UPLOAD_FIELDS;
    Some((record.get(filename)?.as_str()?, record.get(content_type)?.as_str()?, record.get(size)?.as_u64()?))
}

/// The held arguments of `agent_name` read back, with each upload held by
/// its checksum by its place.
type Restored = (Vec<Value>, Vec<(usize, serde_json::Value)>);

fn restore(agent_name: &str, stored: Vec<serde_json::Value>, agents: &[IrAgent], types: &[IrType]) -> Result<Restored, CannotRestore> {
    let changed = |why: String| CannotRestore::Changed(why);
    let agent = agents
        .iter()
        .find(|agent| agent.name == agent_name)
        .ok_or_else(|| changed(format!("the program no longer has `{agent_name}`")))?;
    if stored.len() != agent.params.len() {
        return Err(changed(format!("`{agent_name}` now takes {} arguments, not {}", agent.params.len(), stored.len())));
    }
    let types_by_id: HashMap<DefId, &IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    let mut kept = Vec::new();
    let args = agent
        .params
        .iter()
        .zip(stored)
<<<<<<< HEAD
        .enumerate()
        .map(|(place, (param, json))| {
            let no_longer_reads = |why: String| changed(format!("`{agent_name}`'s `{}` no longer reads the held value: {why}", param.name));
            if matches!(param.ty, Type::Upload(_)) && kept_uploads::kept_name(&json).is_some() {
                let (filename, content_type, size) =
                    upload_fields(&json).ok_or_else(|| no_longer_reads("the held upload has no name, media type or size".to_string()))?;
                let upload = upload_value(filename, content_type, size, UploadContent::Bytes(corvid_crypto::Bytes::new(&[])));
                kept.push((place, json));
                return Ok(upload);
            }
            decode(&param.name, &param.ty, json, &types_by_id).map_err(no_longer_reads)
=======
        .map(|(param, json)| {
            // A route's own records (`path`, the caller) are read by the
            // decoder replay reads a recorded argument with.
            corvid_vm::json_to_argument(&param.name, json, &param.ty, &types_by_id)
                .map_err(|why| changed(format!("`{agent_name}`'s `{}` no longer reads the held value: {why}", param.name)))
>>>>>>> origin/main
        })
        .collect::<Result<_, _>>()?;
    Ok((args, kept))
}
