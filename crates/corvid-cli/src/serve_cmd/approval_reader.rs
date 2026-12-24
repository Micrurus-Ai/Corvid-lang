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

use super::{authorized_caller, HttpMethod, ServeState};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_runtime::approval_decisions::{Answer, Reader};

/// The caller of `GET /__approvals/<id>`, signed in, and what they read:
/// the runtime decides whether they are a reviewer, the requester or
/// neither (`corvid_runtime::approval_decisions::read`). Without a
/// sign-in context there is nobody to read as, and the session check
/// refuses first.
pub(super) fn approval_reader(state: &ServeState, id: &str, headers: &HeaderMap) -> Result<(Reader, serde_json::Value), Response> {
    let route = format!("/__approvals/{id}");
    // Signed in at all: the session is resolved fresh, as for every route.
    let signed_in = corvid_ir::IrRoutePolicy { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
    let caller = authorized_caller(state, &signed_in, HttpMethod::Get, &route, headers)?;
    let Some(ctx) = &state.auth_context else {
        return Err(answered(Answer { status: 401, body: corvid_runtime::route_policy::PolicyRefusal::UNAUTHENTICATED.public_json() }));
    };
    let trace = format!("approval-read-{}", crate::serve_auth::pkce::random_token());
    match corvid_runtime::approval_decisions::read(&super::deciding_server::Serving::new(state), &ctx.auth, &caller.actor, &caller.permissions, id, &trace) {
        (Some(reader), answer) if answer.status == 200 => Ok((reader, answer.body)),
        (_, answer) => Err(answered(answer)),
    }
}

/// An answer the runtime decided, as this server sends it.
fn answered(answer: Answer) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(answer.body)).into_response()
}
