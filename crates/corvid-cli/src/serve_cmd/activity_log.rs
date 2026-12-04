//! Each action call's record in the activity store, and the person's reads
//! of it (agent activity AA-1).
//!
//! Every surface that runs an action for a signed-in person records it
//! here: a page, a live action, an assistant through `/mcp` or a grant. The
//! record keeps the person's confirmation, a reviewer's approval and the
//! execution apart, each set where it happens:
//!
//! - an assistant's request that needs the person is recorded when it is
//!   proposed, its confirmation `pending`;
//! - the person's decision sets the confirmation;
//! - a run sets the execution, or, when an `approve` queues it, the
//!   approval, `pending`;
//! - the reviewer's decision sets the approval, and the run it releases
//!   sets the execution.
//!
//! `GET /__activity` and `GET /__activity/<id>` answer the person's own
//! records, checked afresh through their session.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_driver::RunError;
use corvid_runtime::activity::{ActivityRequest, Approval, Confirmation, Execution, RequestedBy};
use corvid_vm::Value;

use super::actions::ActionEndpoint;
use super::{EnforcedRouteActor, HttpMethod, ServeState};

/// Who asked, from the surface an action call carries.
pub(super) fn requested_by(trace: &serde_json::Value) -> RequestedBy {
    if trace["surface"] == "assistant" {
        let text = |key: &str| trace[key].as_str().map(str::to_string);
        RequestedBy::Assistant { delegation: text("delegation"), label: text("label") }
    } else {
        RequestedBy::Person
    }
}

/// The action's inputs as a JSON object, one field per input parameter, each
/// in the public JSON form the action's own callers send and read, so a
/// choice is `{"variant": ...}` here as in every client, never a bare string
/// a page cannot tell from text.
pub(super) fn inputs_json(state: &ServeState, endpoint: &ActionEndpoint, inputs: &[Value]) -> serde_json::Value {
    let types_by_id: std::collections::HashMap<_, _> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let fields = endpoint
        .params
        .iter()
        .zip(inputs)
        .map(|((name, ty), value)| {
            let encoded = corvid_vm::encode_public_json(value, ty, &types_by_id).unwrap_or_else(|_| corvid_vm::value_to_json(value));
            (name.clone(), encoded)
        })
        .collect::<serde_json::Map<_, _>>();
    serde_json::Value::Object(fields)
}

/// Records a new call for `enforced`, with its execution pending, and answers
/// its ID. A store failure is logged and leaves the call unrecorded, never
/// refused: the history must not stop the work.
pub(super) fn begin(
    state: &ServeState,
    endpoint: &ActionEndpoint,
    enforced: &EnforcedRouteActor,
    inputs: &[Value],
    requested: RequestedBy,
) -> Option<String> {
    let request = ActivityRequest {
        tenant_id: enforced.actor.tenant_id.clone(),
        actor_id: enforced.actor.id.clone(),
        action: endpoint.name.clone(),
        requested_by: requested,
        inputs: inputs_json(state, endpoint, inputs),
        requested_ms: super::epoch_ms(),
    };
    logged(state.activity.record(&request))
}

/// The person's decision on an assistant's request, and, for anything but a
/// confirmation, the call's end: it never runs.
pub(super) fn decided(state: &ServeState, id: Option<&str>, by: &str, status: &str) {
    let Some(id) = id else { return };
    let at = super::epoch_ms();
    logged(state.activity.set_confirmation(id, &Confirmation { status: status.into(), by: Some(by.into()), at_ms: Some(at), id: None, expires_ms: None }));
    if status != "confirmed" {
        let reason = format!("the request was {status}");
        logged(state.activity.set_execution(id, &Execution::Refused { at_ms: at, reason }));
    }
}

/// A check stopped the call before it ran.
pub(super) fn refused(state: &ServeState, id: Option<&str>, reason: &str) {
    let Some(id) = id else { return };
    logged(state.activity.set_execution(id, &Execution::Refused { at_ms: super::epoch_ms(), reason: reason.into() }));
}

/// What the run of `agent` did, on the call's record: its result, its
/// declared error, a failure in public words, or, when an `approve` inside
/// it queued, the approval it waits for.
pub(super) fn ran(state: &ServeState, id: Option<&str>, agent: &str, outcome: &Result<Value, RunError>) {
    let Some(id) = id else { return };
    if let Err(RunError::Interp(error)) = outcome {
        if let Some(approval) = super::approval_queued_id(&error.kind) {
            logged(state.activity.set_approval(id, &Approval { id: approval.to_string(), status: "pending".into(), reviewer: None, at_ms: None }));
            return;
        }
    }
    logged(state.activity.set_execution(id, &execution_of(state, agent, outcome)));
}

/// A succeeded reversible run's change: the rows it wrote, kept for undo,
/// and its entry marked undoable. A run that failed, wrote nothing, or wrote
/// what undo cannot restore offers no undo.
pub(super) fn changed(state: &ServeState, id: &str, outcome: &Result<Value, RunError>, log: &corvid_runtime::change_log::ChangeLog) {
    let succeeded = matches!(outcome, Ok(value) if !matches!(value, Value::ResultErr(_)));
    let changes = log.net_changes();
    if !succeeded || changes.is_empty() || log.unrestorable().is_some() {
        return;
    }
    logged(state.activity.set_changes(id, &changes));
    logged(state.activity.set_undo(id, &serde_json::json!({ "available": true })));
}

/// `POST /__activity/<id>/undo`: undo the person's own reversible change.
/// The action's `requires` is checked for them now; each row the change
/// wrote must still hold the revision it left, or the answer is
/// `Conflict.Changed` with the current rows, and the newer edit is kept.
pub(super) async fn undo(State(state): State<Arc<ServeState>>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let path = format!("/__activity/{id}/undo");
    let enforced = match super::enforce_route_policy(&state, &super::assistant_endpoint::signed_in(), HttpMethod::Post, &path, &headers) {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    let (tenant, actor) = (enforced.actor.tenant_id.clone(), enforced.actor.id.clone());
    let entry = match state.activity.get(&id, &tenant, &actor) {
        Ok(Some(entry)) => entry,
        Ok(None) => return private((StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "unknown_activity" }))).into_response()),
        Err(error) => return store_failure(error),
    };
    let not_undoable = |detail: &str| {
        private((StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "error": "not_undoable", "detail": detail }))).into_response())
    };
    if entry.undo != Some(serde_json::json!({ "available": true })) {
        return not_undoable("this change cannot be undone, or already was");
    }
    let Some(endpoint) = state.action_catalog.iter().find(|endpoint| endpoint.name == entry.action) else {
        return not_undoable("the action no longer exists");
    };
    // The person's authority, now: undoing is calling the action again.
    if endpoint.policy.requires_auth() {
        if let Err(refused) = super::enforce_route_policy(&state, &endpoint.policy, HttpMethod::Post, &endpoint.path, &headers) {
            return refused;
        }
    }
    let changes = match state.activity.changes(&id) {
        Ok(changes) => changes,
        Err(error) => return store_failure(error),
    };
    let at_ms = super::epoch_ms();
    match corvid_vm::undo_changes(&state.ir, &state.runtime, &changes).await {
        Ok(corvid_vm::UndoOutcome::Undone) => {
            logged(state.activity.set_undo(&id, &serde_json::json!({ "status": "undone", "by": actor, "at_ms": at_ms })));
            match state.activity.get(&id, &tenant, &actor) {
                Ok(Some(entry)) => private(Json(entry).into_response()),
                Ok(None) => private((StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "unknown_activity" }))).into_response()),
                Err(error) => store_failure(error),
            }
        }
        Ok(corvid_vm::UndoOutcome::Conflict(current)) => {
            logged(state.activity.set_undo(&id, &serde_json::json!({ "status": "conflict", "at_ms": at_ms, "current": current })));
            let conflict = serde_json::json!({ "tag": "variant", "type": "Conflict", "variant": "Changed", "fields": current });
            private((StatusCode::CONFLICT, Json(conflict)).into_response())
        }
        Err(reason) => {
            eprintln!("corvid serve: undo of {id} failed: {reason}");
            private((StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": "undo_failed" }))).into_response())
        }
    }
}

/// A reviewer decided the approval `approval_id`: its call's approval part,
/// and, when denied, its end.
pub(super) fn reviewed(state: &ServeState, approval_id: &str, reviewer: &str, approved: bool) {
    let Some(id) = logged(state.activity.by_approval(approval_id)).flatten() else { return };
    let at = super::epoch_ms();
    let status = if approved { "approved" } else { "denied" };
    logged(state.activity.set_approval(&id, &Approval { id: approval_id.into(), status: status.into(), reviewer: Some(reviewer.into()), at_ms: Some(at) }));
    if !approved {
        logged(state.activity.set_execution(&id, &Execution::Refused { at_ms: at, reason: "the reviewer denied it".into() }));
    }
}

/// The run an approval released: its execution, apart from the approval.
pub(super) fn ran_after_approval(state: &ServeState, approval_id: &str, agent: &str, outcome: &Result<Value, RunError>) {
    let Some(id) = logged(state.activity.by_approval(approval_id)).flatten() else { return };
    logged(state.activity.set_execution(&id, &execution_of(state, agent, outcome)));
}

fn execution_of(state: &ServeState, agent: &str, outcome: &Result<Value, RunError>) -> Execution {
    let at_ms = super::epoch_ms();
    match outcome {
        Ok(value) => {
            let reply = super::reply_encoding(state, agent);
            let encoded = reply.encode(value, &reply.ty).unwrap_or_else(|reason| serde_json::json!({ "public": reason }));
            match value {
                // The declared error alone, in the shape the action's own
                // reply carries it.
                Value::ResultErr(_) => Execution::Failed { at_ms, error: encoded.get("err").cloned().unwrap_or(encoded) },
                _ => Execution::Succeeded { at_ms, result: encoded },
            }
        }
        Err(error) => Execution::Failed { at_ms, error: serde_json::json!({ "public": super::public_failure::public_failure(error).detail }) },
    }
}

#[derive(serde::Deserialize)]
pub(super) struct ListQuery {
    limit: Option<usize>,
    before: Option<String>,
}

/// `GET /__activity`: the signed-in person's own calls, newest first.
pub(super) async fn list(State(state): State<Arc<ServeState>>, Query(query): Query<ListQuery>, headers: HeaderMap) -> Response {
    let enforced = match signed_in(&state, &headers, "/__activity") {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    match state.activity.list(&enforced.actor.tenant_id, &enforced.actor.id, query.limit.unwrap_or(50), query.before.as_deref()) {
        Ok(entries) => private(Json(serde_json::json!({ "activity": entries })).into_response()),
        Err(error) => store_failure(error),
    }
}

/// `GET /__activity/<id>`: one of the person's own calls; anyone else's is
/// not found.
pub(super) async fn get(State(state): State<Arc<ServeState>>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let enforced = match signed_in(&state, &headers, "/__activity") {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    match state.activity.get(&id, &enforced.actor.tenant_id, &enforced.actor.id) {
        Ok(Some(entry)) => private(Json(entry).into_response()),
        Ok(None) => private((StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "unknown_activity" }))).into_response()),
        Err(error) => store_failure(error),
    }
}

fn signed_in(state: &ServeState, headers: &HeaderMap, path: &str) -> Result<EnforcedRouteActor, Response> {
    super::enforce_route_policy(state, &super::assistant_endpoint::signed_in(), HttpMethod::Get, path, headers)
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(header::CACHE_CONTROL, axum::http::HeaderValue::from_static("private, no-store"));
    response
}

fn store_failure(error: corvid_runtime::RuntimeError) -> Response {
    eprintln!("corvid serve: the activity store failed: {error}");
    private((StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": "activity_unavailable" }))).into_response())
}

fn logged<T>(result: Result<T, corvid_runtime::RuntimeError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("corvid serve: the activity store failed: {error}");
            None
        }
    }
}
