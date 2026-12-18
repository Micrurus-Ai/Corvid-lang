//! A route runner's request that reaches `approve`.
//!
//! Under `corvid serve`, a request to a route or action behind `@approval` runs until
//! its `approve`. The approval is then queued for a reviewer, the request
//! is held, and the caller is answered `202` with the address to poll. A
//! built server's runner does the same here, into the same queue and the
//! same held-request store, from the same code
//! (`queue_approver`, `held_requests`, `approval_answers`), so either
//! server can decide what the other queued.
//!
//! A request with no verified caller has nobody to queue for. Its
//! `approve` is refused, and it is answered `403 approval_required`.

use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::Value;

use super::route_runner_exports::{request, stop};
use crate::approval_queue::{approval_store_in, ApprovalQueueRuntime};
use crate::approvals::{Approver, ProgrammaticApprover};
use crate::held_requests::HeldRequestStore;
use crate::queue_approver::{ApprovalQueuePolicy, ApprovalRequester, QueueApprover};
use crate::RuntimeError;

/// What an entry behind `@approval` declares: its handler, and the policy
/// its source wrote.
#[derive(Deserialize)]
pub(super) struct ApprovalEntry {
    /// The handler the held request runs.
    handler: String,
    policy: corvid_ast::ApprovalSpec,
    /// Whether the handler answers a page.
    #[serde(default)]
    page: bool,
    /// How many arguments the handler takes, all held.
    #[serde(default)]
    arguments: usize,
}

impl ApprovalEntry {
    /// The handler a held request for this entry runs.
    pub(super) fn handler(&self) -> &str {
        &self.handler
    }

    /// Whether the handler answers a page.
    pub(super) fn page(&self) -> bool {
        self.page
    }

    /// How many arguments the handler takes.
    pub(super) fn arguments(&self) -> usize {
        self.arguments
    }
}

/// The handler's arguments as public JSON, in order, as they will be held.
static HELD_ARGUMENTS: Mutex<Vec<Value>> = Mutex::new(Vec::new());

/// Keep one of the handler's arguments, as the public JSON of its type,
/// for the request to be held with if it reaches `approve`. Called once
/// per argument, in order, before the handler runs.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the type of `value`.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_hold_argument(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const std::ffi::c_void) -> i64 {
    let json = unsafe { super::typed_json::native_value_to_json(value, plan, plan_len, typeinfos) }
        .unwrap_or_else(|reason| stop(format!("an argument of a request that can wait for approval has no public JSON form: {reason}")));
    HELD_ARGUMENTS.lock().unwrap().push(json);
    0
}

/// The data directory the queue and the held requests are kept in.
fn data_dir() -> std::path::PathBuf {
    std::env::var("CORVID_SERVE_DATA_DIR")
        .ok()
        .filter(|dir| !dir.trim().is_empty())
        .map(|dir| std::path::PathBuf::from(dir.trim()))
        .unwrap_or_else(|| stop("an approval is queued under CORVID_SERVE_DATA_DIR, which is not set".into()))
}

/// The approver a route runner's request decides `approve` by: the queue,
/// for a verified caller of an entry behind `@approval`; otherwise one
/// that refuses, as `corvid serve`'s does.
pub(super) fn approver(label: &str) -> Arc<dyn Approver> {
    let request = request();
    match (&request.caller, request.approval_entry()) {
        (Some(caller), Some(entry)) => {
            let queue = ApprovalQueueRuntime::open(approval_store_in(&data_dir()))
                .unwrap_or_else(|error| stop(format!("the approval queue did not open: {error}")));
            let requester = ApprovalRequester { actor_id: caller.actor.id.clone(), tenant_id: caller.actor.tenant_id.clone() };
            let policy = ApprovalQueuePolicy {
                route: label.to_string(),
                required_role: entry.policy.role.clone(),
                risk_level: entry.policy.risk.clone(),
                data_class: entry.policy.data.clone(),
                expires_in_ms: entry.policy.expires_ms,
                max_cost_usd: entry.policy.max_cost_usd,
                irreversible: entry.policy.irreversible,
            };
            Arc::new(QueueApprover::new(Arc::new(queue), requester, policy))
        }
        _ => Arc::new(ProgrammaticApprover::always_no()),
    }
}

/// Answer the caller of a request whose `approve` did not pass, and end
/// the run: `202` when its approval was queued, with the request held;
/// `403 approval_required` when it was refused. Any other failure is
/// handed back.
pub(super) fn answer(failure: RuntimeError) -> RuntimeError {
    match failure {
        RuntimeError::ApprovalQueued { approval_id } => {
            let handler = request().approval_entry().map(|entry| entry.handler.clone()).unwrap_or_default();
            let arguments = std::mem::take(&mut *HELD_ARGUMENTS.lock().unwrap());
            // An entry whose request could not be stored is refused at
            // build, so a failure here is the store itself. The approval
            // then answers `409` when decided, and the log says why.
            if let Err(error) = HeldRequestStore::open(&data_dir()).and_then(|store| store.hold(&approval_id, &handler, arguments)) {
                eprintln!("corvid: could not hold the request for approval `{approval_id}`: {error}");
            }
            // An action's call is recorded for its person as waiting.
            super::action_endpoint_exports::waits_for_approval(&approval_id);
            super::route_runner_exports::answer_envelope_at(
                202,
                Some(crate::approval_answers::poll_address(&approval_id)),
                crate::approval_answers::queued(&approval_id),
            )
        }
        RuntimeError::ApprovalDenied { .. } => super::route_runner_exports::answer_envelope(403, crate::approval_answers::required()),
        other => other,
    }
}
