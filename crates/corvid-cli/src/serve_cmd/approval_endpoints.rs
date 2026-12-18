//! Listing, reading, approving and declining a held request.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_ast::HttpMethod;
use corvid_driver::run_ir_with_runtime;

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
    // Only a verified reviewer may decide: a valid session, the permission
    // to decide, the approval's own tenant, and not the requester, with a
    // CSRF double-submit. This short-circuits 404 (unknown), 409 (already
    // decided), 401 and 403. What approving answers is the runtime's.
    let (reviewer, record) =
        match enforce_approval_reviewer(&state, &id, HttpMethod::Post, &headers) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };
    answered(corvid_runtime::approval_decisions::approve(&Serving(&state), &id, &reviewer, &record).await)
}

/// This server, as the runtime's decisions need it: the held request runs
/// in the interpreter, under the served runtime with only its approver
/// swapped.
struct Serving<'a>(&'a Arc<ServeState>);

impl corvid_runtime::approval_decisions::DecisionServer for Serving<'_> {
    type Held = held_requests::HeldRequest;
    type Decision = begun_decision::BegunDecision;

    fn queue(&self) -> &corvid_runtime::approval_queue::ApprovalQueueRuntime {
        &self.0.approval_queue
    }

    fn begin(&self, id: &str, tenant_id: &str) -> Result<Self::Decision, corvid_runtime::approval_decision::CannotBegin> {
        begun_decision::begin(self.0, id, tenant_id)
    }

    fn held(&self, id: &str) -> Option<Result<Self::Held, held_requests::CannotRestore>> {
        self.0.held_requests.get(id, &self.0.ir.agents, &self.0.ir.types)
    }

    fn handler_of<'h>(&self, held: &'h Self::Held) -> &'h str {
        &held.agent
    }

    fn drop_held(&self, id: &str) {
        self.0.held_requests.remove(id);
    }

    fn held_failed(&self, id: &str, detail: &str) {
        self.0.held_requests.set_error(id, detail);
    }

    fn may_still_ask(&self, handler: &str, record: &corvid_runtime::approval_queue::ApprovalQueueRecord) -> bool {
        // Their roles are read fresh and the decision audited, as a durable
        // run checks its person before every run.
        match held_entry_point(self.0, handler) {
            Some((policy, path)) if policy.requires_auth() => {
                authorize_stored_actor(self.0, &record.requester_actor_id, &record.tenant_id, &policy, &path).is_ok()
            }
            _ => true,
        }
    }

    async fn run(&self, held: Self::Held, approver: Arc<granted_approval::GrantedApprover>) -> corvid_runtime::approval_decisions::Ran {
        use corvid_runtime::approval_decisions::Ran;
        // The served runtime with only its approver swapped, as each request
        // gets one: the connector mode, connector calls, model wiring, caller
        // tokens, tools and policies are all the ones serve started with. A
        // fresh runtime here dropped the connector mode and the model wiring,
        // so an approved request that reached a connector or a model failed.
        let bypass_runtime = self.0.runtime.with_approver(approver);
        let reply = reply_encoding(self.0, &held.agent);
        match run_ir_with_runtime(&self.0.ir, Some(&held.agent), held.args, &bypass_runtime).await {
            Ok(value) => Ran::Answered {
                returned_error: matches!(value, corvid_vm::Value::ResultErr(_)),
                encoded: reply.encode(&value, &reply.ty),
            },
            // The answer and the `last_handler_error` a reviewer reads carry
            // the public sentence, never the error's own text, which may
            // hold a URL or a path; the log has it all.
            Err(err) => {
                let failure = public_failure(&err);
                log_failure("approved execution", &failure, &err.user_facing_detail());
                Ran::Failed { detail: failure.detail }
            }
        }
    }

    fn decided_answer(
        &self,
        record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
        handler: &str,
        status: &str,
        detail: Option<String>,
        result: serde_json::Value,
    ) -> serde_json::Value {
        approved_results::kept(self.0, record, handler, approved_answer(self.0, handler, status, detail, result))
    }

    fn reviewed(&self, id: &str, reviewer: &str, approved: bool) {
        activity_log::reviewed(self.0, id, reviewer, approved);
    }

    fn ran_after_approval(&self, id: &str, handler: &str, ran: &corvid_runtime::approval_decisions::Ran) {
        activity_log::ran_after_approval(self.0, id, handler, ran);
    }

    fn log_internal(&self, route: &str, code: &str, cause: &str) {
        super::public_failure::log_internal_failure(route, code, cause);
    }
}

/// An answer the runtime decided, as this server sends it.
fn answered(answer: corvid_runtime::approval_decisions::Answer) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(answer.body)).into_response()
}

/// `POST /__approvals/:id/deny`: the reviewer denies the approval and its
/// held request is dropped; nothing runs. 404 if the approval does not
/// exist, 409 if it is already decided.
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
    // The same reviewer check as approving: 404, 409, 401 and 403. What
    // denying answers is the runtime's.
    let (reviewer, record) =
        match enforce_approval_reviewer(&state, &id, HttpMethod::Post, &headers) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };
    answered(corvid_runtime::approval_decisions::deny(&Serving(&state), &id, &reviewer, &record))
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
