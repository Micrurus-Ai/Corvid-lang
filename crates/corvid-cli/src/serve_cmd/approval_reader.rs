//! Who may read one approval at `GET /__approvals/<id>`, and what each
//! reader is shown (`docs/proposals/the-requester-can-read-their-own-approval.md`).
//!
//! A reviewer, who holds the permission to decide, reads the whole
//! record. The person who made the request reads the state of their own
//! request and nothing else: the `202` they were answered with names this
//! address to poll, and it used to refuse them. Anyone else is refused as
//! before.
//!
//! Who the requester is comes from the approval's record, which was
//! written from the verified session when the request was made. Nothing
//! the caller sends decides it.

use super::{authorized_caller, refused_by_policy, HttpMethod, ServeState, APPROVALS_DECIDE_PERMISSION};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_runtime::route_policy::PolicyRefusal;
use corvid_runtime::AuthActor;

/// A caller allowed to read the approval, and as whom.
pub(super) enum ApprovalReader {
    /// Holds the permission to decide: reads everything, in their tenant.
    Reviewer(AuthActor),
    /// Made the request: reads [`requester_view`].
    Requester(serde_json::Value),
}

/// The caller of `GET /__approvals/<id>`, or the refusal to answer them
/// with. A signed-in caller who is neither a reviewer nor the requester
/// is refused exactly as one who asks for an id that does not exist, so
/// an id is never confirmed to someone it does not belong to.
pub(super) fn approval_reader(state: &ServeState, id: &str, headers: &HeaderMap) -> Result<ApprovalReader, Response> {
    let route = format!("/__approvals/{id}");
    // Signed in at all: the session is resolved fresh, as for every route.
    let signed_in = corvid_ir::IrRoutePolicy { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
    let caller = authorized_caller(state, &signed_in, HttpMethod::Get, &route, headers)?;
    if caller.permissions.iter().any(|held| held == APPROVALS_DECIDE_PERMISSION) {
        return Ok(ApprovalReader::Reviewer(caller.actor));
    }
    let own = match state.approval_queue.get(id) {
        Ok(Some(record)) if record.tenant_id == caller.actor.tenant_id && record.requester_actor_id == caller.actor.id => Some(record),
        Ok(_) => None,
        Err(error) => {
            let body = serde_json::json!({ "error": "approval_queue_get_failed", "detail": error.to_string() });
            return Err((StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response());
        }
    };
    // The decision is audited either way, under the requirement that was
    // actually applied: the permission to decide, or being the requester.
    if let Some(ctx) = &state.auth_context {
        let trace = format!("approval-read-{}", crate::serve_auth::pkce::random_token());
        let summary = format!("permission:{APPROVALS_DECIDE_PERMISSION} or the requester");
        ctx.auth.record_authorization_decision_or_say_why(&route, Some(&caller.actor.id), Some(&caller.actor.tenant_id), &summary, own.is_some(), &trace);
    }
    match own {
        Some(record) => {
            let ran = match state.approval_queue.whether_it_ran(&record) {
                Ok(ran) => ran,
                Err(error) => {
                    let body = serde_json::json!({ "error": "approval_queue_get_failed", "detail": error.to_string() });
                    return Err((StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response());
                }
            };
            let mut view = requester_view(&record, ran);
            super::approved_results::add_to(&mut view, state, &record, super::approved_results::Reader::Requester);
            Ok(ApprovalReader::Requester(view))
        }
        None => Err(refused_by_policy(PolicyRefusal::INSUFFICIENT_AUTHORITY)),
    }
}

/// What the requester reads: which request, what it asked to do, and
/// where it stands, with whether it ran (`yes`, `no` or `unknown`: a
/// request closed as denied may have run without needing the approval);
/// what it returned is added by `approved_results`. Not the arguments, which the program computed and
/// may hold what the requester never sent; not the reviewer's retry
/// details; not the tenant or the requester's own id.
fn requester_view(record: &corvid_runtime::approval_queue::ApprovalQueueRecord, ran: corvid_runtime::approval_queue::WhetherItRan) -> serde_json::Value {
    serde_json::json!({
        "id": record.id,
        "action": record.action,
        "status": record.status,
        "ran": ran.as_str(),
        "created_ms": record.created_ms,
        "updated_ms": record.updated_ms,
    })
}
