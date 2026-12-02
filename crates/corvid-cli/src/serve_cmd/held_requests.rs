//! Requests held for approval (durable held requests HR-1,
//! `docs/proposals/durable-held-requests.md`).
//!
//! When a request reaches `approve`, its approval is queued and the request
//! itself, its agent and arguments, is held here until a reviewer decides.
//! With a serve data directory the held request is written beside the
//! approval queue (`held_requests.sqlite`) as each argument's lossless
//! encoding (`corvid_vm::value_to_json`), and read back against the agent's
//! current parameter types, so an approval decided after a restart still
//! runs the request it approved. Without one it stays in memory, as the
//! approval queue does.
//!
//! An argument that cannot be written faithfully is refused when it would
//! be held, never stored as something else: a `Secret` (whose encoding is
//! the redaction marker) or a held upload (whose encoding is its size and
//! digest).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use corvid_ir::{IrAgent, IrType};
use corvid_resolve::DefId;
use corvid_types::Type;
use corvid_vm::Value;
use rusqlite::{params, Connection, OptionalExtension};

/// One request held for its approval.
#[derive(Clone, Debug)]
pub(super) struct HeldRequest {
    pub agent: String,
    pub args: Vec<Value>,
    /// The public sentence of the last failed approved run, for a reviewer
    /// reading why the approval is still pending.
    pub last_handler_error: Option<String>,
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

/// Why a held request could not be read back.
#[derive(Debug)]
pub(super) enum CannotRestore {
    /// The program changed since the request was held: the agent is gone,
    /// or its parameters no longer read the stored arguments.
    Changed(String),
    Store(String),
}

pub(super) struct HeldRequests {
    memory: Mutex<HashMap<String, HeldRequest>>,
    disk: Option<Mutex<Connection>>,
}

impl HeldRequests {
    pub(super) fn in_memory() -> Self {
        Self { memory: Mutex::default(), disk: None }
    }

    /// The store in `dir`, beside the approval queue.
    pub(super) fn open(dir: &Path) -> Result<Self, String> {
        Ok(Self { memory: Mutex::default(), disk: Some(Mutex::new(open_store(&held_store_in(dir))?)) })
    }

    /// Hold `args` for `agent` under `approval_id`.
    pub(super) fn hold(&self, approval_id: &str, agent: &IrAgent, args: &[Value]) -> Result<(), CannotHold> {
        let Some(disk) = &self.disk else {
            self.memory.lock().unwrap().insert(
                approval_id.to_string(),
                HeldRequest { agent: agent.name.clone(), args: args.to_vec(), last_handler_error: None },
            );
            return Ok(());
        };
        for param in &agent.params {
            if let Some(reason) = unstorable(&param.ty) {
                return Err(CannotHold::Parameter { name: param.name.clone(), reason });
            }
        }
        let encoded: Vec<serde_json::Value> = args.iter().map(corvid_vm::value_to_json).collect();
        disk.lock()
            .unwrap()
            .execute(
                "insert or replace into held_requests (approval_id, agent, args_json, last_handler_error, created_ms)
                 values (?1, ?2, ?3, null, ?4)",
                params![approval_id, agent.name, serde_json::Value::Array(encoded).to_string(), corvid_runtime::tracing::now_ms() as i64],
            )
            .map_err(|error| CannotHold::Store(error.to_string()))?;
        Ok(())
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
        let row: Option<(String, String, Option<String>)> = match disk
            .lock()
            .unwrap()
            .query_row(
                "select agent, args_json, last_handler_error from held_requests where approval_id = ?1",
                params![approval_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
        {
            Ok(row) => row,
            Err(error) => return Some(Err(CannotRestore::Store(error.to_string()))),
        };
        let (agent_name, args_json, last_handler_error) = row?;
        Some(restore(&agent_name, &args_json, agents, types).map(|args| HeldRequest {
            agent: agent_name,
            args,
            last_handler_error,
        }))
    }

    /// Record why the last approved run of `approval_id` failed.
    pub(super) fn set_error(&self, approval_id: &str, detail: &str) {
        match &self.disk {
            None => {
                if let Some(held) = self.memory.lock().unwrap().get_mut(approval_id) {
                    held.last_handler_error = Some(detail.to_string());
                }
            }
            Some(disk) => {
                let _ = disk.lock().unwrap().execute(
                    "update held_requests set last_handler_error = ?2 where approval_id = ?1",
                    params![approval_id, detail],
                );
            }
        }
    }

    /// The last failure recorded for `approval_id`, without reading its
    /// arguments back.
    pub(super) fn last_error(&self, approval_id: &str) -> Option<String> {
        match &self.disk {
            None => self.memory.lock().unwrap().get(approval_id).and_then(|held| held.last_handler_error.clone()),
            Some(disk) => disk
                .lock()
                .unwrap()
                .query_row(
                    "select last_handler_error from held_requests where approval_id = ?1",
                    params![approval_id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()
                .ok()
                .flatten()
                .flatten(),
        }
    }

    /// Stop holding `approval_id`'s request: it ran, or it was denied.
    pub(super) fn remove(&self, approval_id: &str) {
        match &self.disk {
            None => {
                self.memory.lock().unwrap().remove(approval_id);
            }
            Some(disk) => {
                let _ = disk.lock().unwrap().execute("delete from held_requests where approval_id = ?1", params![approval_id]);
            }
        }
    }
}

/// The held-request store serve keeps in its data directory, beside the
/// approval queue (`serve_cmd::approval_store_in`).
pub(crate) fn held_store_in(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("held_requests.sqlite")
}

fn open_store(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|error| format!("open `{}`: {error}", path.display()))?;
    conn.execute_batch(
            "create table if not exists held_requests (
                 approval_id text primary key,
                 agent text not null,
                 args_json text not null,
                 last_handler_error text,
                 created_ms integer not null
             );",
        )
        .map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
    Ok(conn)
}

/// Drop the request held for `approval_id`, when `corvid approvals deny`
/// or `expire` decides its approval outside serve (durable held requests
/// HR-3): a decided approval never runs, so its request is not kept. The
/// store is the one beside `approvals_store`; when there is none, nothing
/// was held on disk.
pub(crate) fn forget(approvals_store: &Path, approval_id: &str) -> Result<(), String> {
    let Some(dir) = approvals_store.parent() else { return Ok(()) };
    let path = held_store_in(dir);
    if !path.exists() {
        return Ok(());
    }
    open_store(&path)?
        .execute("delete from held_requests where approval_id = ?1", params![approval_id])
        .map(|_| ())
        .map_err(|error| format!("forget the held request `{approval_id}`: {error}"))
}

/// Why a value of `ty` cannot be written to the store, if it cannot.
fn unstorable(ty: &Type) -> Option<&'static str> {
    if ty.mentions(&|ty| matches!(ty, Type::Secret)) {
        Some("a `Secret` is never written to the approval store")
    } else if ty.mentions(&|ty| matches!(ty, Type::Upload(_))) {
        Some("an upload is not kept beside the approval store")
    } else {
        None
    }
}

fn restore(agent_name: &str, args_json: &str, agents: &[IrAgent], types: &[IrType]) -> Result<Vec<Value>, CannotRestore> {
    let changed = |why: String| CannotRestore::Changed(why);
    let agent = agents
        .iter()
        .find(|agent| agent.name == agent_name)
        .ok_or_else(|| changed(format!("the program no longer has `{agent_name}`")))?;
    let stored: Vec<serde_json::Value> =
        serde_json::from_str(args_json).map_err(|error| CannotRestore::Store(format!("the held arguments are unreadable: {error}")))?;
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

/// Every approval-gated entry point whose request could not be held on
/// disk, as a sentence naming it and the parameter. Serve refuses to start
/// with a data directory while any is left, so a request is never queued
/// for an approval it could not survive a restart with.
pub(super) fn unholdable_entry_points(ir: &corvid_ir::IrFile) -> Vec<String> {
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
    use super::*;

    #[test]
    fn a_secret_or_an_upload_anywhere_in_a_parameter_cannot_be_held() {
        assert!(unstorable(&Type::Secret).is_some());
        assert!(unstorable(&Type::Option(Box::new(Type::Secret))).is_some());
        assert!(unstorable(&Type::Upload(Box::new(Type::Bytes))).is_some());
        assert!(unstorable(&Type::List(Box::new(Type::Int))).is_none());
        assert!(unstorable(&Type::actor()).is_none(), "the caller is held and re-read");
    }
}
