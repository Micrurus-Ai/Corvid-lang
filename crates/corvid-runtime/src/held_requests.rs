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
//! encoding is the redaction marker, or an upload, whose encoding is its
//! size and digest ([`unstorable`], [`unholdable_entry_points`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use corvid_ir::IrAgent;
use corvid_types::Type;
use rusqlite::{params, Connection, OptionalExtension};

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
}

/// The held-request store in a server's data directory.
pub struct HeldRequestStore {
    conn: Mutex<Connection>,
}

/// The file the store is kept in, beside the approval queue.
pub fn held_store_in(data_dir: &Path) -> PathBuf {
    data_dir.join("held_requests.sqlite")
}

impl HeldRequestStore {
    /// The store in `dir`, made if it is not there.
    pub fn open(dir: &Path) -> Result<Self, String> {
        Ok(Self { conn: Mutex::new(open_store(&held_store_in(dir))?) })
    }

    /// Hold `arguments` for `agent` under `approval_id`.
    pub fn hold(&self, approval_id: &str, agent: &str, arguments: Vec<serde_json::Value>) -> Result<(), String> {
        self.conn
            .lock()
            .unwrap()
            .execute(
                "insert or replace into held_requests (approval_id, agent, args_json, last_handler_error, created_ms)
                 values (?1, ?2, ?3, null, ?4)",
                params![approval_id, agent, serde_json::Value::Array(arguments).to_string(), crate::tracing::now_ms() as i64],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// The request held under `approval_id`; `Ok(None)` when none is.
    pub fn get(&self, approval_id: &str) -> Result<Option<Held>, String> {
        let row: Option<(String, String, Option<String>)> = self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "select agent, args_json, last_handler_error from held_requests where approval_id = ?1",
                params![approval_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let Some((agent, args_json, last_handler_error)) = row else { return Ok(None) };
        let arguments = serde_json::from_str(&args_json).map_err(|error| format!("the held arguments are unreadable: {error}"))?;
        Ok(Some(Held { agent, arguments, last_handler_error }))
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
    pub fn carry(&self, approval_id: &str, next_id: &str) -> Result<(), String> {
        let copied = self
            .conn
            .lock()
            .unwrap()
            .execute(
                "insert or replace into held_requests (approval_id, agent, args_json, last_handler_error, created_ms)
                 select ?2, agent, args_json, null, created_ms from held_requests where approval_id = ?1",
                params![approval_id, next_id],
            )
            .map_err(|error| error.to_string())?;
        if copied == 1 { Ok(()) } else { Err(format!("no request is held for approval `{approval_id}`")) }
    }

    /// Stop holding `approval_id`'s request: it ran, or it was denied.
    pub fn remove(&self, approval_id: &str) {
        let _ = self.conn.lock().unwrap().execute("delete from held_requests where approval_id = ?1", params![approval_id]);
    }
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
/// or `expire` decides its approval outside a server: a decided approval
/// never runs, so its request is not kept. The store is the one beside
/// `approvals_store`; when there is none, nothing was held on disk.
pub fn forget(approvals_store: &Path, approval_id: &str) -> Result<(), String> {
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
pub fn unstorable(ty: &Type) -> Option<&'static str> {
    if ty.mentions(&|ty| matches!(ty, Type::Secret)) {
        Some("a `Secret` is never written to the approval store")
    } else if ty.mentions(&|ty| matches!(ty, Type::Upload(_))) {
        Some("an upload is not kept beside the approval store")
    } else {
        None
    }
}

/// Every approval-gated entry point whose request could not be held on
/// disk, as a sentence naming it and the parameter. A server refuses to
/// start with a data directory while any is left, so a request is never
/// queued for an approval it could not survive a restart with.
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
    use super::*;

    #[test]
    fn a_secret_or_an_upload_anywhere_in_a_parameter_cannot_be_held() {
        assert!(unstorable(&Type::Secret).is_some());
        assert!(unstorable(&Type::Option(Box::new(Type::Secret))).is_some());
        assert!(unstorable(&Type::Upload(Box::new(Type::Bytes))).is_some());
        assert!(unstorable(&Type::List(Box::new(Type::Int))).is_none());
        assert!(unstorable(&Type::actor()).is_none(), "the caller is held and re-read");
    }

    #[test]
    fn a_held_request_is_read_back_as_it_was_written_until_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = HeldRequestStore::open(dir.path()).unwrap();
        assert_eq!(store.get("a").unwrap(), None);
        let arguments = vec![serde_json::json!(7), serde_json::json!({ "reason": "charged twice" })];
        store.hold("a", "close_as_refunded", arguments.clone()).unwrap();
        store.set_error("a", "the helpdesk did not answer");
        let held = Held { agent: "close_as_refunded".into(), arguments, last_handler_error: Some("the helpdesk did not answer".into()) };
        // Another server opening the same directory reads the same request.
        assert_eq!(HeldRequestStore::open(dir.path()).unwrap().get("a").unwrap(), Some(held));
        assert_eq!(store.last_error("a").as_deref(), Some("the helpdesk did not answer"));
        forget(&dir.path().join("approvals.sqlite"), "a").unwrap();
        assert_eq!(store.get("a").unwrap(), None);
    }
}
