//! Grants of authority to an assistant (B11-2b): `POST /__delegations`,
//! `GET /__delegations` and `DELETE /__delegations/:id`.
//!
//! A signed-in person grants an assistant the actions they choose, each at
//! `confirm` or `allow`, for at most the source's `delegation: up_to` cap.
//! The answer carries a bearer token, shown once and stored only as a hash.
//! The routes exist only when the source declares the cap: without it no
//! grant can be issued.
//!
//! A grant authorizes nothing by itself. Each call made with it is checked
//! against what the grant names, what the source offers to assistants, and
//! what the person may do at that moment (see `enforce_grant`).
//!
//! What the routes check and answer is `corvid_runtime::delegation_grants`,
//! which a built server's runner answers them with too; this file checks
//! the session and adapts.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{on, MethodFilter, MethodRouter};
use axum::Json;
use corvid_ast::{AssistantMode, HttpMethod};
use corvid_ir::IrRoutePolicy;
use corvid_runtime::delegation_grants::{self as grants, Answer, Done, Granter, OfferedAction, DELEGATIONS_PATH};
use serde_json::json;

use super::actions::ActionEndpoint;
use super::{answer_in_its_run, enforce_route_policy, epoch_ms, ServeState};

/// The three grant routes, or none when the source declares no cap.
pub(super) fn routes(catalog: &[Arc<ActionEndpoint>], cap_secs: Option<u64>) -> Vec<(String, MethodRouter<Arc<ServeState>>)> {
    let Some(cap_secs) = cap_secs else { return Vec::new() };
    let offered: Arc<Vec<OfferedAction>> = Arc::new(catalog.iter().filter_map(|e| offered(e)).collect());
    let collection = on(MethodFilter::GET, |State(state): State<Arc<ServeState>>, headers: axum::http::HeaderMap| async move {
        list(&state, &headers)
    })
    .on(MethodFilter::POST, move |State(state): State<Arc<ServeState>>, headers: axum::http::HeaderMap, body: Bytes| {
        let offered = offered.clone();
        async move { create(&state, &offered, cap_secs, &headers, &body) }
    });
    let one = on(MethodFilter::DELETE, move |State(state): State<Arc<ServeState>>, Path(id): Path<String>, headers: axum::http::HeaderMap| async move {
        revoke(&state, &id, &headers)
    });
    vec![(DELEGATIONS_PATH.to_string(), collection), (format!("{DELEGATIONS_PATH}/:id"), one)]
}

/// An action offered to assistants, as a grant is checked against it.
fn offered(endpoint: &ActionEndpoint) -> Option<OfferedAction> {
    let line = endpoint.assistants.as_ref()?;
    Some(OfferedAction {
        name: endpoint.name.clone(),
        allows: line.mode == AssistantMode::Allow,
        requirement: corvid_runtime::RoutePolicyRequirement {
            authenticated: endpoint.policy.authenticated,
            roles: endpoint.policy.roles.clone(),
            permissions: endpoint.policy.permissions.clone(),
        },
    })
}

/// Any signed-in person, through their session (and CSRF for changes).
fn signed_in() -> IrRoutePolicy {
    IrRoutePolicy { authenticated: true, roles: Vec::new(), permissions: Vec::new() }
}

fn refused(status: StatusCode, error: &str, detail: &str) -> Response {
    (status, Json(json!({ "error": error, "detail": detail }))).into_response()
}

/// Say in the log why any store failed, and answer, with what the
/// route did traced in the request's run under `label`: a grant made, or
/// revoked with every call still waiting under it, as a built server's
/// grant runner records it.
fn answered(state: &ServeState, label: &str, answer: Answer, done: Done) -> Response {
    for failure in done.store_failures {
        super::public_failure::log_internal_failure(label, "store_failed", &failure.to_string());
    }
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let response = match answer.body {
        Some(body) => (status, Json(body)).into_response(),
        None => status.into_response(),
    };
    answer_in_its_run(state, label, done.traces, response)
}

/// `POST /__delegations`.
fn create(state: &ServeState, offered: &[OfferedAction], cap_secs: u64, headers: &axum::http::HeaderMap, body: &[u8]) -> Response {
    let enforced = match enforce_route_policy(state, &signed_in(), HttpMethod::Post, DELEGATIONS_PATH, headers) {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    let Some(ctx) = &state.auth_context else { return refused(StatusCode::UNAUTHORIZED, "authentication_required", "") };
    let granter = Granter { actor_id: &enforced.actor.id, tenant_id: &enforced.actor.tenant_id };
    let (answer, done) = grants::create(&ctx.auth, &ctx.role_permissions, offered, cap_secs, granter, body, epoch_ms());
    answered(state, &format!("POST {DELEGATIONS_PATH}"), answer, done)
}

/// `GET /__delegations`: the person's grants, without their tokens.
fn list(state: &ServeState, headers: &axum::http::HeaderMap) -> Response {
    let enforced = match enforce_route_policy(state, &signed_in(), HttpMethod::Get, DELEGATIONS_PATH, headers) {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    let Some(ctx) = &state.auth_context else { return refused(StatusCode::UNAUTHORIZED, "authentication_required", "") };
    let (answer, done) = grants::list(&ctx.auth, &enforced.actor.id, epoch_ms());
    answered(state, &format!("GET {DELEGATIONS_PATH}"), answer, done)
}

/// `DELETE /__delegations/:id`: the person revokes one of their grants.
fn revoke(state: &ServeState, id: &str, headers: &axum::http::HeaderMap) -> Response {
    let path = format!("{DELEGATIONS_PATH}/{id}");
    let enforced = match enforce_route_policy(state, &signed_in(), HttpMethod::Delete, &path, headers) {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    let Some(ctx) = &state.auth_context else { return refused(StatusCode::UNAUTHORIZED, "authentication_required", "") };
    let (answer, done) = grants::revoke(&ctx.auth, &state.activity, id, &enforced.actor.id, epoch_ms());
    answered(state, &format!("DELETE {DELEGATIONS_PATH}/{{id}}"), answer, done)
}
