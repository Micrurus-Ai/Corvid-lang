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
//! queue does.
//!
//! The store itself, and what cannot be held in it, are
//! `corvid_runtime::held_requests`, which every Corvid server uses. This
//! file turns the interpreter's values into what is stored, and back.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use corvid_ir::{IrAgent, IrType};
use corvid_resolve::DefId;
use corvid_runtime::held_record::{CallRecordStore, RecordsInMemory};
use corvid_runtime::held_requests::{unstorable, HeldRequestStore};
use corvid_types::Type;
use corvid_vm::Value;

pub(crate) use corvid_runtime::held_requests::{forget, unholdable_entry_points};

/// One request held for its approval.
#[derive(Clone, Debug)]
pub(super) struct HeldRequest {
    pub agent: String,
    pub args: Vec<Value>,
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
    /// The records of requests held in memory.
    memory_records: Arc<RecordsInMemory>,
    disk: Option<Arc<HeldRequestStore>>,
}

impl HeldRequests {
    pub(super) fn in_memory() -> Self {
        Self { memory: Mutex::default(), memory_records: Arc::default(), disk: None }
    }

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
            );
            return Ok(());
        };
        for param in &agent.params {
            if let Some(reason) = unstorable(&param.ty) {
                return Err(CannotHold::Parameter { name: param.name.clone(), reason });
            }
        }
        let encoded: Vec<serde_json::Value> = args.iter().map(corvid_vm::value_to_json).collect();
        disk.hold_with_record(approval_id, &agent.name, encoded, record_key).map_err(CannotHold::Store)
    }

    /// The request held under `approval_id`, its arguments read back
    /// against `agents`' current parameter types. `None` when none is held.
    pub(super) fn get(
        &self,
        approval_id: &str,
        agents: &[IrAgent],
        types: &[IrType],
    ) -> Option<Result<HeldRequest, CannotRestore>> {
        let Some(disk) = &self.disk else {
            return self.memory.lock().unwrap().get(approval_id).cloned().map(Ok);
        };
        let held = match disk.get(approval_id) {
            Ok(held) => held?,
            Err(error) => return Some(Err(CannotRestore::Store(error))),
        };
        Some(restore(&held.agent, held.arguments, agents, types).map(|args| HeldRequest {
            agent: held.agent,
            args,
            last_handler_error: held.last_handler_error,
            record_key: held.record_key,
        }))
    }

    /// Whether a request is already held under `approval_id`: a request
    /// asked again joins the approval of the one that waits, and the
    /// request held there stays as it was.
    pub(super) fn is_held(&self, approval_id: &str) -> bool {
        match &self.disk {
            None => self.memory.lock().unwrap().contains_key(approval_id),
            Some(disk) => matches!(disk.get(approval_id), Ok(Some(_))),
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
            Some(disk) => disk.set_error(approval_id, detail),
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
            Some(disk) => disk.carry(approval_id, next_id),
        }
    }

    /// The last failure recorded for `approval_id`, without reading its
    /// arguments back.
    pub(super) fn last_error(&self, approval_id: &str) -> Option<String> {
        match &self.disk {
            None => self.memory.lock().unwrap().get(approval_id).and_then(|held| held.last_handler_error.clone()),
            Some(disk) => disk.last_error(approval_id),
        }
    }

    /// Stop holding `approval_id`'s request: it ran, or it was denied.
    pub(super) fn remove(&self, approval_id: &str) {
        match &self.disk {
            None => {
                let removed = self.memory.lock().unwrap().remove(approval_id);
                // The record goes with the last step that names it.
                if let Some(key) = removed.and_then(|held| held.record_key) {
                    self.drop_record(&key);
                }
            }
            Some(disk) => disk.remove(approval_id),
        }
    }
}

fn restore(agent_name: &str, stored: Vec<serde_json::Value>, agents: &[IrAgent], types: &[IrType]) -> Result<Vec<Value>, CannotRestore> {
    let changed = |why: String| CannotRestore::Changed(why);
    let agent = agents
        .iter()
        .find(|agent| agent.name == agent_name)
        .ok_or_else(|| changed(format!("the program no longer has `{agent_name}`")))?;
    if stored.len() != agent.params.len() {
        return Err(changed(format!("`{agent_name}` now takes {} arguments, not {}", agent.params.len(), stored.len())));
    }
    let types_by_id: HashMap<DefId, &IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    agent
        .params
        .iter()
        .zip(stored)
        .map(|(param, json)| {
            decode(&param.name, &param.ty, json, &types_by_id)
                .map_err(|why| changed(format!("`{agent_name}`'s `{}` no longer reads the held value: {why}", param.name)))
        })
        .collect()
}

/// Read one held argument back. A route's own records (`path`, `query`,
/// the caller) are structs named after their parameter, which the general
/// decoder does not build, so they are read field by field here.
fn decode(name: &str, ty: &Type, json: serde_json::Value, types_by_id: &HashMap<DefId, &IrType>) -> Result<Value, String> {
    match (ty, json) {
        (Type::RouteParams(fields), serde_json::Value::Object(mut object)) => {
            let mut values = Vec::with_capacity(fields.len());
            for (field, field_ty) in fields {
                let json = object.remove(field).ok_or_else(|| format!("field `{field}` is missing"))?;
                values.push((field.clone(), decode(field, field_ty, json, types_by_id)?));
            }
            Ok(Value::Struct(corvid_vm::StructValue::new(DefId(0), name, values)))
        }
        (ty, json) => corvid_vm::json_to_value(json, ty, types_by_id).map_err(|error| error.to_string()),
    }
}
