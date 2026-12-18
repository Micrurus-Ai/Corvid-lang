//! Listing, reading, approving and declining a held request.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_ast::HttpMethod;
use corvid_driver::run_ir_with_runtime;
use corvid_runtime::approval_authorization::ApprovalActorContext;

use super::caller::{authorize_stored_actor, cookie_value, enforce_route_policy};
use super::public_failure::{log_failure, public_failure};
use super::reply::{approved_answer, reply_encoding};
use super::{
    activity_log, approval_reader, approvals_page, approved_results, begun_decision, browser_form, epoch_ms, granted_approval,
    held_requests, ServeState,
};

pub(super) use corvid_runtime::approval_reviewer::APPROVALS_DECIDE_PERMISSION;

/// The answer when the approval store fails: `code` and a fixed sentence,
/// with `extra` fields beside them. The store's own error, which can name
/// files and internals, goes to the server's log, as a route's does.
fn store_failure(route: &str, code: &'static str, error: &dyn std::fmt::Display, extra: serde_json::Value) -> Response {
    super::public_failure::log_internal_failure(route, code, &error.to_string());
    let mut body = serde_json::json!({ "error": code, "detail": corvid_runtime::approval_reviewer::APPROVAL_STORE_FAILED });
    if let (Some(body), serde_json::Value::Object(extra)) = (body.as_object_mut(), extra) {
        body.extend(extra);
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
}

/// The verified reviewer of approval `id` and its still-pending record, or
/// the answer to a caller who may not decide it. The decision and every
/// answer are `corvid_runtime::approval_reviewer`'s; this reads the
/// request's credentials for it, as `authorized_caller` does for a route.
fn enforce_approval_reviewer(
    state: &ServeState,
    id: &str,
    method: HttpMethod,
    headers: &axum::http::HeaderMap,
) -> Result<(corvid_runtime::AuthActor, corvid_runtime::approval_queue::ApprovalQueueRecord), Response>
{
    use corvid_runtime::approval_reviewer::{reviewer_of, SignIn};
    use corvid_runtime::route_policy::{SessionCredentials, CSRF_COOKIE, CSRF_HEADER};

    let ctx = state.auth_context.as_ref();
    let sign_in = ctx.map(|ctx| SignIn { auth: &ctx.auth, role_permissions: &ctx.role_permissions, csrf_secret: &ctx.csrf_secret });
    let session = ctx.and_then(|ctx| cookie_value(headers, &ctx.cookie.name));
    let csrf_cookie = cookie_value(headers, CSRF_COOKIE);
    let credentials = SessionCredentials {
        session: session.as_deref(),
        csrf_cookie: csrf_cookie.as_deref(),
        csrf_header: headers.get(CSRF_HEADER).and_then(|value| value.to_str().ok()),
    };
    let trace = format!("approval-authz-{}", crate::serve_auth::pkce::random_token());
    reviewer_of(&state.approval_queue, sign_in, id, method.as_str(), credentials, &trace, epoch_ms()).map_err(|refusal| {
        if let Some(cause) = refusal.log_detail() {
            let code = refusal.public_json()["error"].as_str().unwrap_or("approval_refused").to_string();
            super::public_failure::log_internal_failure(&format!("{} /__approvals/{id}", method.as_str()), &code, cause);
        }
        let status = StatusCode::from_u16(refusal.status()).unwrap_or(StatusCode::FORBIDDEN);
        (status, [(axum::http::header::CONTENT_TYPE, "application/json")], refusal.public_json().to_string()).into_response()
    })
}

/// Authenticate an approval-control-plane read. The authority is the
/// same declared permission used for decisions; GET needs no CSRF but
/// still resolves a fresh, non-revoked session on every request.
fn enforce_approval_read(
    state: &ServeState,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<corvid_runtime::AuthActor, Response> {
    let policy = corvid_ir::IrRoutePolicy {
        authenticated: true,
        roles: Vec::new(),
        permissions: vec![APPROVALS_DECIDE_PERMISSION.to_string()],
    };
    enforce_route_policy(state, &policy, HttpMethod::Get, route_path, headers)
        .map(|enforced| enforced.actor)
}

/// `GET /__approvals` — list pending approvals for the verified
/// operator's tenant. No process-global tenant or cross-tenant scan.
pub(super) async fn list_approvals(
    State(state): State<Arc<ServeState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let actor = match enforce_approval_read(&state, "/__approvals", &headers) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    // What is to be approved is listed with its arguments, not only its
    // name. Arguments that cannot be read fail the listing: a reviewer is
    // never shown a request with them silently left out.
    let listed = state.approval_queue.list_by_tenant(&actor.tenant_id).and_then(|records| {
        records
            .into_iter()
            .filter(|r| r.status == "pending")
            .map(|r| {
                let arguments = state.approval_queue.arguments(&r.tenant_id, &r.id)?;
                Ok((r, arguments))
            })
            .collect::<Result<Vec<_>, corvid_runtime::RuntimeError>>()
    });
    match listed {
        // A person's browser gets the page; a program gets the JSON.
        Ok(waiting) if browser_form::accepts_page(&headers) => {
            let waiting: Vec<approvals_page::Waiting> = waiting
                .into_iter()
                .map(|(r, arguments)| approvals_page::Waiting {
                    own: r.requester_actor_id == actor.id,
                    asked_again: state.approval_queue.asked_again(&r.id).unwrap_or(0),
                    id: r.id,
                    action: r.action,
                    arguments,
                    // Who asked, by the name they signed in with (readiness
                    // 175): an id such as `dev:ana` only when no name is known.
                    requester: state
                        .auth_context
                        .as_ref()
                        .and_then(|ctx| ctx.auth.get_actor(&r.requester_actor_id).ok().flatten())
                        .map(|person| person.display_name)
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or(r.requester_actor_id),
                    created_ms: r.created_ms,
                    expires_ms: r.expires_ms,
                    risk: r.risk_level,
                    data: r.data_class,
                    max_cost: r.max_cost_usd.to_string(),
                    irreversible: r.irreversible,
                })
                .collect();
            let csrf = cookie_value(&headers, corvid_runtime::route_policy::CSRF_COOKIE);
            approvals_page::page(&waiting, &actor.display_name, csrf.as_deref(), epoch_ms())
        }
        Ok(waiting) => {
            let entries: Vec<serde_json::Value> = waiting
                .iter()
                .map(|(r, arguments)| {
                    serde_json::json!({
                        "id": r.id,
                        "action": r.action,
                        "arguments": arguments,
                        "status": r.status,
                        "tenant_id": r.tenant_id,
                        "requester_actor_id": r.requester_actor_id,
                        "created_ms": r.created_ms,
                        "expires_ms": r.expires_ms,
                        "asked_again": state.approval_queue.asked_again(&r.id).unwrap_or(0),
                    })
                })
                .collect();
            (StatusCode::OK, Json(serde_json::json!({ "approvals": entries }))).into_response()
        }
        Err(e) => store_failure("GET /__approvals", "approval_queue_list_failed", &e, serde_json::json!({})),
    }
}

/// `POST /__approvals/:id/approve` — slice `serve-6`. Reviewer marks the
/// approval granted; the server transitions the queue record, looks
/// up the pending invocation captured at queue time, re-runs the
/// agent under an always-yes approver (the approval is already
/// granted at this layer, so the inner `approve` boundary must pass
/// without re-queuing), and returns the agent's result. Errors:
/// 404 if the approval doesn't exist, 409 if already decided or no
/// pending invocation linked, 500 if the queue transition or the
/// re-execution itself failed.
pub(super) async fn approve_approval(
    State(state): State<Arc<ServeState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    // The approver's page posts a plain form, which carries the CSRF
    // token in its reserved field; a program sends the header. Either
    // way the one double-submit check reads it. A browser is then shown
    // what happened as a page.
    let checked = browser_form::with_form_csrf(&headers, &body);
    let answer = approve_decision(state, id, checked).await;
    if browser_form::wants_page(&headers) {
        return approvals_page::decision_page(answer, "Approved").await;
    }
    answer
}

async fn approve_decision(state: Arc<ServeState>, id: String, headers: axum::http::HeaderMap) -> Response {
    // Slice 52f-4b: only a verified reviewer — a valid session, the
    // `approvals.decide` permission, the approval's own tenant, and NOT
    // the requester — may decide, with a CSRF double-submit. This
    // short-circuits 404 (unknown) / 409 (already decided) / 401 / 403.
    let (reviewer, record) =
        match enforce_approval_reviewer(&state, &id, HttpMethod::Post, &headers) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };

    // The queue's own authorization runs BEFORE the held request does: the
    // request's side effect cannot be undone, so an approval past its
    // expiry, or one delegated to someone else, must never run it. The
    // transition below checks the same rule again, but only after the run.
    if let Some(refused) = refuse_before_running(&state, &id, &reviewer, &record) {
        return refused;
    }

    // One decision at a time, for every server sharing the approval's
    // store: the held request runs for one approval only, and a denial
    // cannot land while it runs. Returning without recording gives the
    // decision back, and the approval is pending again.
    let mut decision = match begun_decision::begin(&state, &id, &record.tenant_id) {
        Ok(decision) => decision,
        Err(cannot) => return refused(cannot.refusal(&id)),
    };

    // 33Q2 — peek the pending invocation BEFORE transitioning the
    // queue. If the handler errors, the approval stays at `pending`
    // so the reviewer can retry without re-granting; the invocation
    // stays held for the retry path. Pre-33Q2,
    // `queue.approve()` ran first and then the invocation was
    // pop'd unconditionally — a handler 500 left the approval
    // permanently `approved` AND the invocation gone, so neither
    // /approve (409 already-decided) nor a re-POST of the original
    // request (would create a NEW approval — silently double-
    // billing the reviewer's authorization) could recover. That's
    // the regression anonymous-2026-06-04 P1.2 documented.
    //
    // The invocation is CLONED, not removed; removal only happens
    // after the queue transition succeeds (which itself only runs
    // after the handler succeeds).
    // Held beside the approval queue, so it is here after a restart when a
    // data directory is set (durable held requests HR-1), and read back
    // against the program as it is now.
    let invocation = match state.held_requests.get(&id, &state.ir.agents, &state.ir.types) {
        Some(Ok(held)) => held,
        Some(Err(held_requests::CannotRestore::Changed(why))) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "held_request_changed",
                    "id": id,
                    "detail": format!("the program changed since this request was held, so it does not run: {why}. Deny it, and send the request again."),
                })),
            )
                .into_response();
        }
        Some(Err(held_requests::CannotRestore::Store(why))) => {
            eprintln!("corvid serve: could not read the request held for approval `{id}`: {why}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "held_request_unreadable", "id": id })),
            )
                .into_response();
        }
        None => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "no_pending_invocation",
                    "id": id,
                    "detail": "approval is pending but no request is held for it, so there is nothing to run. Without CORVID_SERVE_DATA_DIR a held request lives only in the process that queued it; deny the approval and send the request again.",
                })),
            )
                .into_response();
        }
    };

    // The person who asked must still be allowed to ask (durable held
    // requests HR-2): approval can come much later, after a restart, and a
    // reviewer's yes never lends the requester authority they have lost.
    // Their roles are read fresh and the decision audited, as a durable run
    // checks its person before every run.
    if let Some((policy, path)) = held_entry_point(&state, &invocation.agent) {
        if policy.requires_auth()
            && authorize_stored_actor(&state, &record.requester_actor_id, &record.tenant_id, &policy, &path).is_err()
        {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "requester_lost_access",
                    "id": id,
                    "detail": "the person who made this request can no longer call it, so it does not run; deny the approval",
                })),
            )
                .into_response();
        }
    }

    // Re-run the held request under an approver that answers yes to the
    // one call the reviewer was shown, once, and to nothing else. Data
    // can have changed since the request was held, so the re-run can
    // reach its `approve` with other arguments, or reach another
    // `approve`; every one of them used to be answered yes.
    let shown = match state.approval_queue.arguments(&record.tenant_id, &id) {
        Ok(arguments) => arguments,
        Err(e) => {
            eprintln!("corvid serve: could not read what approval `{id}` was shown as: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": "approval_arguments_unreadable", "id": id }))).into_response();
        }
    };
    let granted = Arc::new(granted_approval::GrantedApprover::new(record.action.clone(), shown.clone()));

    // The served runtime with only its approver swapped, as each request
    // gets one: the connector mode, connector calls, model wiring, caller
    // tokens, tools and policies are all the ones serve started with. A
    // fresh runtime here dropped the connector mode and the model wiring,
    // so an approved request that reached a connector or a model failed.
    let bypass_runtime = state.runtime.with_approver(granted.clone());
    let reply = reply_encoding(&state, &invocation.agent);
    let outcome = run_ir_with_runtime(
        &state.ir,
        Some(&invocation.agent),
        invocation.args,
        &bypass_runtime,
    )
    .await;

    // The request asked for something the reviewer was not shown, or did
    // not reach what they approved. It is not recorded as approved, and
    // stays pending for a reviewer to deny; the person sends it again.
    if let Some(changed) = approval_no_longer_as_shown(&granted, &record.action, &shown) {
        state.held_requests.set_error(&id, &changed);
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": "approval_changed", "id": id, "detail": changed, "approval_status": "pending" })),
        )
            .into_response();
    }

    match outcome {
        // The request ran to its end without reaching the approved call:
        // what it does no longer needs approval. Its work is done, so it
        // must not stay held to be run again. Nothing was approved, and
        // the record says so: the approval is closed as not needed.
        Ok(value) if !granted.used() => {
            let actor = reviewer_context(&reviewer, &record);
            let reason = corvid_runtime::approval_queue::NOT_NEEDED_REASON;
            if let Err(e) = decision.deny_after_running(&actor, reason) {
                return store_failure(&format!("POST /__approvals/{id}/approve"), "approval_transition_failed", &e, serde_json::json!({ "handler_outcome": "succeeded" }));
            }
            state.held_requests.remove(&id);
            activity_log::ran_after_approval(&state, &id, &invocation.agent, &Ok(value.clone()));
            (
                StatusCode::OK,
                Json(approved_results::kept(&state, &record, &invocation.agent, approved_answer(
                    &state,
                    &invocation.agent,
                    "not_needed",
                    Some(format!("the request ran without asking for `{}`, so nothing was approved", approvals_page::call_text(&record.action, &shown))),
                    reply.encode(&value, &reply.ty).unwrap_or_else(|reason| serde_json::json!({ "error": "unencodable_response", "detail": reason })),
                ))),
            )
                .into_response()
        }
        Ok(value) => {
            // Handler succeeded — NOW transition the queue and pop
            // the pending invocation. The 200 response carries the
            // re-executed agent's result. The transition records the
            // durable decision under the VERIFIED reviewer (52f-4b); the
            // queue's own tenant + self-approval checks run again as
            // defense in depth (the reviewer's role is set to the
            // approval's `required_role`, since the HTTP layer already
            // authorized via the `approvals.decide` permission).
            let actor = reviewer_context(&reviewer, &record);
            if let Err(e) = decision.approve_after_running(&actor, "approved via /__approvals/:id/approve") {
                // The request ran and its decision could not be written.
                // The decision is not given back: the approval stays
                // begun, reads as interrupted, and only a denial closes
                // it, so the request cannot run a second time.
                return store_failure(&format!("POST /__approvals/{id}/approve"), "approval_transition_failed", &e, serde_json::json!({ "handler_outcome": "succeeded" }));
            }
            state.held_requests.remove(&id);
            activity_log::reviewed(&state, &id, &reviewer.id, true);
            activity_log::ran_after_approval(&state, &id, &invocation.agent, &Ok(value.clone()));
            (
                StatusCode::OK,
                Json(approved_results::kept(&state, &record, &invocation.agent, approved_answer(
                    &state,
                    &invocation.agent,
                    "approved",
                    None,
                    reply.encode(&value, &reply.ty).unwrap_or_else(|reason| serde_json::json!({ "error": "unencodable_response", "detail": reason })),
                ))),
            )
                .into_response()
        }
        Err(err) => {
            // Handler errored — KEEP the approval pending, keep the
            // pending invocation, capture the error for diagnostic
            // surfacing via GET. The reviewer can /approve again to
            // retry (transient failure) or /deny to terminate
            // (permanent failure). Adversarial: a permanently-broken
            // handler creates a replayable approval but the reviewer
            // can /deny to exit; nothing here bypasses the original
            // approve boundary because retrying /approve still runs
            // the same one-call grant, local to this handler call.
            //
            // The 500 body and the `last_handler_error` a reviewer reads
            // over HTTP carry the public sentence, never the error's own
            // text, which may hold a URL or a path; the log has it all.
            let failure = public_failure(&err);
            log_failure("approved execution", &failure, &err.user_facing_detail());
            let detail = failure.detail.clone();
            state.held_requests.set_error(&id, &detail);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "approved_execution_failed",
                    "detail": detail,
                    "approval_status": "pending",
                    "retry": {
                        "possible": true,
                        "url": format!("/__approvals/{id}/approve"),
                        "note": "approval was not consumed; POST again to retry, or POST /__approvals/<id>/deny to terminate the pending invocation if the handler is permanently broken",
                    },
                })),
            )
                .into_response()
        }
    }
}

/// Why a re-run asked for something the reviewer did not approve, in
/// words for them; `None` when it asked for nothing else.
fn approval_no_longer_as_shown(
    granted: &granted_approval::GrantedApprover,
    action: &str,
    shown: &[serde_json::Value],
) -> Option<String> {
    use granted_approval::NotGranted;
    let approved = approvals_page::call_text(action, shown);
    let next = "Deny this approval and ask the person to send the request again";
    match granted.not_granted() {
        Some(NotGranted::Other { label, arguments }) => Some(format!(
            "the request did not run as shown: it was approved as `{approved}` and now asks for `{}`, which nobody was shown. {next}.",
            approvals_page::call_text(&label, &arguments)
        )),
        Some(NotGranted::Again) => {
            Some(format!("the request did not run as shown: it asked for `{approved}` a second time, and it was approved once. {next}."))
        }
        None => None,
    }
}

/// `POST /__approvals/:id/deny` — slice `serve-6`. Reviewer marks the
/// approval denied; the server transitions the queue record and
/// drops the pending invocation. No re-execution happens. 404 if
/// the approval doesn't exist, 409 if already decided.
/// A refusal the runtime words, as this server answers it.
fn refused(refusal: corvid_runtime::approval_reviewer::ReviewerRefusal) -> Response {
    let status = StatusCode::from_u16(refusal.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], refusal.public_json().to_string()).into_response()
}

pub(super) async fn deny_approval(
    State(state): State<Arc<ServeState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let checked = browser_form::with_form_csrf(&headers, &body);
    let answer = deny_decision(state, id, checked).await;
    if browser_form::wants_page(&headers) {
        return approvals_page::decision_page(answer, "Denied").await;
    }
    answer
}

async fn deny_decision(state: Arc<ServeState>, id: String, headers: axum::http::HeaderMap) -> Response {
    // Slice 52f-4b: same reviewer enforcement as approve — 404/409/401/403.
    let (reviewer, record) =
        match enforce_approval_reviewer(&state, &id, HttpMethod::Post, &headers) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };

    // One decision at a time, as for approving. A decision that a server
    // began and never recorded, because it stopped, is closed by this
    // denial: the audit record names it and says its request may have run.
    let actor = reviewer_context(&reviewer, &record);
    let denied = match begun_decision::begin(&state, &id, &record.tenant_id) {
        Ok(mut decision) => decision.deny(&actor, "denied via /__approvals/:id/deny"),
        Err(begun_decision::CannotBegin::Interrupted { begun_by, .. }) => state
            .approval_queue
            .close_interrupted_decision(&id, &record.tenant_id, &actor, &begun_by, corvid_runtime::tracing::now_ms())
            .map(|_| ()),
        Err(cannot) => return refused(cannot.refusal(&id)),
    };
    if let Err(e) = denied {
        return store_failure(&format!("POST /__approvals/{id}/deny"), "approval_transition_failed", &e, serde_json::json!({}));
    }

    // Drop the pending invocation; it will never re-execute.
    state.held_requests.remove(&id);
    activity_log::reviewed(&state, &id, &reviewer.id, false);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "denied",
            "id": id,
        })),
    )
        .into_response()
}

/// The queue-transition actor context for a VERIFIED reviewer (slice
/// 52f-4b). The real authority — the `approvals.decide` permission — was
/// already checked at the HTTP layer by `enforce_approval_reviewer`; the
/// queue's own tenant + self-approval checks run again as defense in
/// depth on the reviewer's real id + tenant, and its `required_role`
/// check is satisfied by construction (there is no anonymous reviewer and
/// no magic role gate).
/// Refuse an approval the queue would refuse to record, before its held
/// request runs: `410 approval_expired` (and the approval is marked
/// expired) past its expiry, `403 approval_refused` for any other rule the
/// queue holds, such as a delegation to someone else.
fn refuse_before_running(
    state: &ServeState,
    id: &str,
    reviewer: &corvid_runtime::AuthActor,
    record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
) -> Option<Response> {
    let now = corvid_runtime::tracing::now_ms();
    let actor = reviewer_context(reviewer, record);
    if now >= record.expires_ms {
        let _ = state.approval_queue.expire(id, &record.tenant_id, &actor.actor_id, Some("expired before approval"), now);
        // An expired approval never runs, so its held request is dropped.
        state.held_requests.remove(id);
        return Some(
            (
                StatusCode::GONE,
                Json(serde_json::json!({
                    "error": "approval_expired",
                    "id": id,
                    "detail": "the approval expired before it was approved, so its request did not run; send the request again for a new approval",
                })),
            )
                .into_response(),
        );
    }
    let refused = corvid_runtime::authorize_approval_transition(
        record,
        &actor,
        corvid_runtime::ApprovalTransitionKind::Approve,
        now,
    )
    .err()?;
    Some(
        (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "approval_refused", "id": id, "detail": refused.to_string() })),
        )
            .into_response(),
    )
}

fn reviewer_context(
    reviewer: &corvid_runtime::AuthActor,
    record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
) -> ApprovalActorContext {
    // `enforce_approval_reviewer` has just proved the actor actually
    // holds this exact source-declared role. This is evidence carried
    // into the queue transition, not a fabricated grant.
    ApprovalActorContext {
        actor_id: reviewer.id.clone(),
        tenant_id: reviewer.tenant_id.clone(),
        role: record.required_role.clone(),
    }
}

/// `GET /__approvals/<id>` — fetch one queued approval.
pub(super) async fn get_approval(
    State(state): State<Arc<ServeState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
) -> Response {
    // A reviewer reads the whole record; the person who made the request
    // reads the state of their own (`approval_reader`).
    // A person's browser, which "See where it stands" brought here, is
    // shown a page; a program keeps the JSON.
    let browser = corvid_runtime::browser_answers::accepts_page(headers.get(axum::http::header::ACCEPT).and_then(|value| value.to_str().ok()));
    let answer = |view: serde_json::Value, may_decide: bool| -> Response {
        if browser {
            axum::response::Html(corvid_runtime::browser_answers::approval_page(&view, may_decide)).into_response()
        } else {
            (StatusCode::OK, Json(view)).into_response()
        }
    };
    let actor = match approval_reader::approval_reader(&state, &id, &headers) {
        Ok(approval_reader::ApprovalReader::Reviewer(actor)) => actor,
        Ok(approval_reader::ApprovalReader::Requester(view)) => return answer(view, false),
        Err(response) => return response,
    };
    let found = state.approval_queue.get(&id).and_then(|record| match record {
        Some(record) if record.tenant_id == actor.tenant_id => {
            let arguments = state.approval_queue.arguments(&record.tenant_id, &record.id)?;
            let ran = state.approval_queue.whether_it_ran(&record)?;
            Ok(Some((record, arguments, ran)))
        }
        _ => Ok(None),
    });
    match found {
        Ok(Some((record, arguments, ran))) => {
            // 33Q2 — surface the captured `last_handler_error` (if any)
            // from the held request so a reviewer probing why an
            // approval is still `pending` after they POSTed /approve
            // can see "the handler errored with <message>; you may
            // retry or deny" instead of guessing.
            let last_handler_error = state.held_requests.last_error(&id);
            let mut body = serde_json::json!({
                "id": record.id,
                "action": record.action,
                "arguments": arguments,
                "status": record.status,
                "ran": ran.as_str(),
                "tenant_id": record.tenant_id,
                "requester_actor_id": record.requester_actor_id,
                "created_ms": record.created_ms,
                "updated_ms": record.updated_ms,
            });
            if let Some(err) = last_handler_error {
                body["last_handler_error"] = serde_json::json!(err);
                body["retry_possible"] = serde_json::json!(true);
            }
            // A reviewer was sent the result when they approved; it is
            // here when they come back to the request.
            approved_results::add_to(&mut body, &state, &record, approved_results::Reader::Reviewer);
            answer(body, true)
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "approval_not_found", "id": id })),
        )
            .into_response(),
        Err(e) => store_failure(&format!("GET /__approvals/{id}"), "approval_queue_get_failed", &e, serde_json::json!({})),
    }
}

/// The `requires` policy and path of the route or action whose handler is
/// `agent`, for re-checking a held request's requester at approve time.
pub(super) fn held_entry_point(state: &ServeState, agent: &str) -> Option<(corvid_ir::IrRoutePolicy, String)> {
    let ir = &state.ir;
    if let Some(defined) = ir.agents.iter().find(|candidate| candidate.name == agent) {
        if let Some(action) = ir.actions.iter().find(|action| action.agent == defined.id) {
            return Some((action.policy.clone(), format!("{}{}", corvid_types::action_input::ACTIONS_PATH, action.name)));
        }
    }
    ir.servers
        .iter()
        .flat_map(|server| server.routes.iter())
        .find(|route| route.handler_agent == agent)
        .and_then(|route| route.policy.clone().map(|policy| (policy, route.path.clone())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failure of the approval store is answered with its code and a
    /// fixed sentence, never the store's own words, which can name files.
    #[tokio::test]
    async fn a_store_failure_keeps_its_cause_out_of_the_answer() {
        let cause = "disk I/O error at /srv/app/data/approvals.sqlite";
        let answer = store_failure("POST /__approvals/apr-1/deny", "approval_transition_failed", &cause, serde_json::json!({ "handler_outcome": "succeeded" }));
        assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = axum::body::to_bytes(answer.into_body(), 1 << 16).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "error": "approval_transition_failed",
                "detail": corvid_runtime::approval_reviewer::APPROVAL_STORE_FAILED,
                "handler_outcome": "succeeded",
            })
        );
    }
}
