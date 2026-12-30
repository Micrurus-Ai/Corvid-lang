//! One request through one route.

use std::collections::HashMap;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_driver::{run_ir_answering_page, Runtime, Value};
use corvid_ir::IrType;
use corvid_public_json::refused_input::{error_code, Sent, WhichRules};
use corvid_resolve::DefId;
use corvid_types::Type;
use corvid_vm::UnknownFields;

use crate::request_text::urlencoded_record;
use corvid_runtime::queue_approver::{ApprovalQueuePolicy, ApprovalRequester, QueueApprover};
use corvid_runtime::request_run::{self, RunStart, StartedRun};

use super::caller::{enforce_route_policy, optional_route_actor, stub_actor_value, EnforcedRouteActor};
use super::plain_answers::{bad_request, holding_rules, internal_error, invalid_body, no_route_answers, refused_values};
use super::reply::{capture_pending_invocation_if_queued, finish, reply_encoding};
use super::route_table::{bind_path, RouteMeta};
use super::upload_body::{parse_multipart_upload, RouteRequestBody};
use super::{browser_form, epoch_ms, request_traces, time_limit, ServeState};

/// Execute a declared route: parse path params / query struct / typed
/// body from the request, then invoke the route's synthetic handler
/// agent with `[path, query?, body?, actor?]` in its declared param
/// order (slice 52a).
pub(super) async fn run_route(
    state: Arc<ServeState>,
    meta: Arc<RouteMeta>,
    request_path: &str,
    raw_query: String,
    headers: axum::http::HeaderMap,
    body: RouteRequestBody,
) -> Response {
    // Which route a path reaches is decided by the rule a built server
    // carries too (`corvid_runtime::route_path`), and the path's named
    // segments are read by it, decoded once.
    let Some(named) = corvid_runtime::route_path::reaches(&meta.route_path, request_path) else {
        return no_route_answers();
    };
    // Whether a page script fetched this, to put a part of a page into the
    // page it is on, by the rule a built server's runner reads too.
    let fetched_by_a_script = corvid_runtime::page_part::fetched_by_a_script(|name| headers.get(name).and_then(|value| value.to_str().ok()));

    // Verified webhooks (B16): a provider's signature is checked over the
    // exact bytes that arrived before anything else reads the request.
    // The checker refuses `requires` and uploads on a verified route, so
    // the body is always buffered here. A refusal is recorded in the day's
    // record of refused deliveries, not as a run; a verified delivery's
    // check is recorded in the run that handles it, below.
    let mut verified_delivery = None;
    if let Some(webhook) = &meta.webhook {
        let RouteRequestBody::Buffered(bytes) = &body else {
            return internal_error("request_body_mode_mismatch", "a verified route reached the streaming upload path");
        };
        match super::webhook::check(webhook, state.request_traces.as_deref(), &meta.route_path, &headers, bytes, epoch_ms()) {
            Ok(verified) => verified_delivery = Some(verified),
            Err(refused) => return refused,
        }
    }

    // Slice 52f: enforce the route's `requires` policy BEFORE parsing the
    // body, assembling args, or executing any handler or effect. On
    // success it yields the authenticated typed `actor`; a missing/invalid
    // session is 401, insufficient authority (or a CSRF failure) is 403.
    let enforced_actor = match &meta.policy {
        Some(policy) if policy.requires_auth() => {
            // A browser's form carries the CSRF token in its reserved
            // field, since a plain form cannot send a header; a program
            // sends the header. The one double-submit check reads either.
            let checked = match &body {
                RouteRequestBody::Buffered(bytes) => browser_form::with_form_csrf(&headers, bytes),
                _ => headers.clone(),
            };
            match enforce_route_policy(&state, policy, meta.method, &meta.route_path, &checked) {
                Ok(actor) => Some(actor),
                Err(resp) => return resp,
            }
        }
        // `requires anyone`: everyone is let in, and `actor` says who is
        // signed in, if anyone.
        Some(policy) => {
            let checked = match &body {
                RouteRequestBody::Buffered(bytes) => browser_form::with_form_csrf(&headers, bytes),
                _ => headers.clone(),
            };
            match optional_route_actor(&state, policy, meta.method, &meta.route_path, &checked) {
                Ok(actor) => actor,
                Err(resp) => return resp,
            }
        }
        None => None,
    };

    // The request reached its handler's stage, so it is a run from here,
    // as on a built server, whose runner opens the run before it reads the
    // request's path, query or body: a value refused from here on is
    // answered in that run, and its answer names the run in `Corvid-Run`.
    // The check is the run's first event after its request.
    let label = format!("{} {}", meta.method.as_str(), meta.route_path);
    let opened = open_request_run(&state, &label);
    if let Some(verified) = &verified_delivery {
        verified.record(&opened);
    }
    let handler_started = std::sync::atomic::AtomicBool::new(false);
    let response = answer_in_run(&state, meta.clone(), &opened, &named, &raw_query, &headers, body, enforced_actor, fetched_by_a_script, &handler_started).await;
    // A request refused before the handler started ends the run with its
    // status and the code its answer carries, whatever the status: a value
    // refused (400) or a form sent in another media type (415), as an
    // action's call records it. `refused_in_run` records only a refusal.
    let response = if handler_started.load(std::sync::atomic::Ordering::Acquire) {
        response
    } else {
        refused_in_run(&opened, response).await
    };
    with_run_header(&state, &opened, response)
}

/// `response`, answered in the request's run `opened` before its handler or
/// action started: a refusal (any 4xx answer) is recorded as the run's last
/// event (`corvid_runtime::record_refused_request`), its status and the
/// error code of the body it sends, as a built server's runner records it.
/// Any other answer records nothing. The response goes out unchanged. A
/// route and an action's call both end a refused run through this one
/// function.
pub(super) async fn refused_in_run(opened: &Runtime, response: Response) -> Response {
    if !response.status().is_client_error() {
        return response;
    }
    let (parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return Response::from_parts(parts, axum::body::Body::empty());
    };
    corvid_runtime::record_refused_request(opened, parts.status.as_u16(), &bytes);
    Response::from_parts(parts, axum::body::Body::from(bytes))
}

/// Read the request's path, query and body, and run the handler, in the
/// request's run `opened`. A refused value is answered here, as the
/// handler's answer is; the caller names the run on either.
#[allow(clippy::too_many_arguments)]
async fn answer_in_run(
    state: &Arc<ServeState>,
    meta: Arc<RouteMeta>,
    opened: &Runtime,
    named: &[(String, String)],
    raw_query: &str,
    headers: &axum::http::HeaderMap,
    body: RouteRequestBody,
    enforced_actor: Option<EnforcedRouteActor>,
    fetched_by_a_script: bool,
    handler_started: &std::sync::atomic::AtomicBool,
) -> Response {
    let lets_anyone_in = meta.policy.as_ref().is_some_and(|policy| !policy.requires_auth());

    let types_by_id: HashMap<DefId, &IrType> =
        state.ir.types.iter().map(|t| (t.id, t)).collect();

    // Path params → a `path` struct value.
    let path_lookup: HashMap<&str, &str> = named.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
    let path_value = match bind_path(&meta.path_params, &types_by_id, |name| path_lookup.get(name).copied().map(Into::into)) {
        Ok(value) => value,
        Err(error) => return bad_request(error_code(Sent::Path, WhichRules::BuiltIn), &error),
    };

    // Query string → the declared query struct value.
    let query_value = match &meta.query_ty {
        Some(ty) => match holding_rules(&state, Sent::Query, || urlencoded_record(&raw_query, ty, &types_by_id, Sent::Query, UnknownFields::Ignore)) {
            Ok(Ok(v)) => Some(v),
            Ok(Err(e)) => return refused_values(e.error, Sent::Query, &e.by_rules),
            Err(refused) => return refused,
        },
        None => None,
    };

    // Request body → the declared body value. An `Upload<Format>` body
    // is parsed from the multipart request (slice 52c-2); every other
    // body type is typed JSON.
    let mut posted_form = None;
    let body_value = match &meta.body_ty {
        Some(ty) if meta.form_encoded => {
            let media_type = headers.get(axum::http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                .unwrap_or("").trim();
            if !media_type.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
                return (StatusCode::UNSUPPORTED_MEDIA_TYPE, Json(serde_json::json!({
                    "error": "unsupported_media_type", "detail": "expected application/x-www-form-urlencoded"
                }))).into_response();
            }
            let RouteRequestBody::Buffered(bytes) = body else {
                return internal_error("request_body_mode_mismatch", "form requires a buffered body");
            };
            let Ok(text) = std::str::from_utf8(&bytes) else {
                return bad_request(error_code(Sent::Form, WhichRules::BuiltIn), "form body must be UTF-8");
            };
            // The answer is marked with the form that was posted, so a
            // person's browser gets a refused form back holding what was
            // typed, and a form sent for approval named as its page names
            // it (`browser_form::failures_as_pages`).
            let posted = browser_form::PostedRouteForm { record: ty.clone(), posted: bytes.clone() };
            posted_form = Some(posted.clone());
            let refused_form = |mut answer: Response| {
                answer.extensions_mut().insert(posted);
                answer
            };
            // A field nobody declared is refused, as a JSON body's is,
            // except in a verified delivery, for the reason a JSON one's is
            // skipped below.
            let unknown = if meta.webhook.is_some() { UnknownFields::Ignore } else { UnknownFields::Reject };
            match holding_rules(&state, Sent::Form, || urlencoded_record(text, ty, &types_by_id, Sent::Form, unknown)) {
                Ok(Ok(value)) => Some(value),
                Ok(Err(err)) => return refused_form(refused_values(err.error, Sent::Form, &err.by_rules)),
                Err(refused) => return refused_form(refused),
            }
        }
        Some(Type::Upload(_)) => {
            let Some(policy) = &meta.upload_policy else {
                return internal_error(
                    "upload_policy_missing",
                    "compiled upload route reached runtime without its required policy",
                );
            };
            let RouteRequestBody::StreamingUpload(body) = body else {
                return internal_error(
                    "upload_body_not_streaming",
                    "compiled upload route reached a non-streaming request path",
                );
            };
            match parse_multipart_upload(
                &headers,
                body,
                meta.upload_format.as_deref(),
                policy,
                state.held_uploads.as_deref(),
            )
            .await
            {
                Ok(v) => Some(v),
                Err(resp) => return resp,
            }
        }
        // `body Bytes`: the bytes exactly as they arrived, whatever their
        // media type, for a signature or a format the program reads itself.
        Some(Type::Bytes) => {
            let RouteRequestBody::Buffered(body) = body else {
                return internal_error(
                    "request_body_mode_mismatch",
                    "non-upload route reached the streaming upload request path",
                );
            };
            Some(Value::Bytes(corvid_crypto::Bytes::new(&body)))
        }
        Some(ty) => {
            let RouteRequestBody::Buffered(body) = body else {
                return internal_error(
                    "request_body_mode_mismatch",
                    "non-upload route reached the streaming upload request path",
                );
            };
            // Read keeping each number's text, so a refused number is
            // answered as it was sent.
            let sent = match corvid_public_json::sent_json::SentJson::read(&body) {
                Ok(sent) => sent,
                Err(e) => return bad_request("invalid_json", &e.to_string()),
            };
            // A body that gives a key two values is refused before it is
            // read. Not a verified delivery's: its provider writes it, and
            // signed every byte, so no one between read another value.
            if meta.webhook.is_none() {
                if let Some(refused) = corvid_public_json::action_input_refusals::keys_given_twice(sent.repeated_keys(), Sent::Body) {
                    return super::plain_answers::json_text_answer(StatusCode::BAD_REQUEST, refused.to_json_text());
                }
            }
            // Route bodies follow the published contract, which declares
            // `additionalProperties: false`, so undeclared keys are refused.
            // A verified route's body is the provider's payload, which the
            // provider defines and adds fields to without notice, as with
            // `T.from_json` on an outside API; its declared fields are read
            // and the rest skipped.
            let unknown = if meta.webhook.is_some() { UnknownFields::Ignore } else { UnknownFields::Reject };
            match holding_rules(&state, Sent::Body, || sent.reading(|json| corvid_vm::decode_public_json_every_refusal(json, ty, &types_by_id, unknown))) {
                Ok(Ok(v)) => Some(v),
                Ok(Err(e)) => return invalid_body(&e),
                Err(refused) => return refused,
            }
        }
        None => None,
    };

    // Assemble args in the handler agent's declared param order.
    let mut args: Vec<Value> = Vec::new();
    for name in &meta.param_names {
        match name.as_str() {
            "path" => args.push(path_value.clone()),
            "query" => args.push(query_value.clone().unwrap_or(Value::Nothing)),
            "body" => args.push(body_value.clone().unwrap_or(Value::Nothing)),
            // An `Option<Actor>` on a route that lets anyone in.
            "actor" if lets_anyone_in => args.push(match &enforced_actor {
                Some(enforced) => Value::OptionSome(corvid_vm::value::BoxedValue::new(enforced.value.clone())),
                None => Value::OptionNone,
            }),
            "actor" => args.push(
                enforced_actor
                    .as_ref()
                    .map(|enforced| enforced.value.clone())
                    .unwrap_or_else(stub_actor_value),
            ),
            _ => {}
        }
    }

    handler_started.store(true, std::sync::atomic::Ordering::Release);
    // Where a refusal the handler returns says its fields were sent: a
    // posted form, or else the body of a request that has one, or else
    // the query.
    let sent = match (&posted_form, meta.method) {
        (Some(_), _) => Sent::Form,
        (None, corvid_ast::HttpMethod::Get | corvid_ast::HttpMethod::Delete | corvid_ast::HttpMethod::Head) => Sent::Query,
        (None, _) => Sent::Body,
    };
    // The request is read, so its clock starts.
    let opened = time_limit::limited(opened, time_limit::of_handler(&state.ir, &meta.handler_agent));
    let label = format!("{} {}", meta.method.as_str(), meta.route_path);
    let handled = run_handler(state.clone(), meta, opened.clone(), args, enforced_actor, sent, fetched_by_a_script);
    let mut response = time_limit::answer_in_time(state, &label, &opened, handled).await;
    if let Some(posted) = posted_form {
        response.extensions_mut().insert(posted);
    }
    response
}

/// Run the route's handler on `args` in the request's run `opened`, and
/// answer what it returned, naming the run. Everything the request leaves
/// behind (its approval, its run's trace) is written here, so it is
/// written whether or not its caller is still waiting.
async fn run_handler(
    state: Arc<ServeState>,
    meta: Arc<RouteMeta>,
    opened: Runtime,
    args: Vec<Value>,
    enforced_actor: Option<EnforcedRouteActor>,
    sent: Sent,
    fetched_by_a_script: bool,
) -> Response {
    let label = format!("{} {}", meta.method.as_str(), meta.route_path);
    // Kept until the request is answered: the same request sent meanwhile
    // waits, then joins the approval this run reaches.
    let (joined, _running) = match start_or_join(&state, &opened, enforced_actor.as_ref(), meta.approval_policy.as_ref(), &label, &args).await {
        Ok(running) => (None, running),
        Err(stopped) => (Some(stopped), None),
    };
    let request_runtime = runtime_in_run(&state, &opened, enforced_actor.as_ref(), meta.approval_policy.as_ref(), label, &args);
    // The page's refusal, when it was returned with one, comes back with
    // this request's own result, never through anything another request
    // could see. The same request already waiting is joined, and nothing
    // runs.
    let (outcome, page_status) = match joined {
        Some(stopped) => (Err(stopped), None),
        None => match run_ir_answering_page(&state.ir, Some(&meta.handler_agent), args.clone(), &request_runtime).await {
            Ok((value, page_status)) => (Ok(value), page_status),
            Err(error) => (Err(error), None),
        },
    };
    capture_pending_invocation_if_queued(&state, &request_runtime, &meta.handler_agent, &args, &outcome);
    let route = format!("{} {}", meta.method.as_str(), meta.route_path);
    let response = finish(
        outcome,
        sent,
        page_status,
        meta.response_kind,
        &state.page_scripts,
        meta.page_language.as_deref(),
        fetched_by_a_script,
        reply_encoding(&state, &meta.handler_agent),
        route,
        opened.request_stop().cloned(),
    );
    with_run_header(&state, &opened, response)
}

/// The request's run, opened as soon as the request reaches its handler's
/// stage and before anything reads its path, query or body (an action's
/// input included): the process runtime recording to a run of its own
/// whose first event names the route, when the program records its
/// requests (`traces:`, lineage L3b), and the process runtime itself when
/// it does not.
pub(super) fn open_request_run(state: &ServeState, label: &str) -> Runtime {
    let Some(traces) = &state.request_traces else { return state.runtime.clone() };
    let runtime = traces.record_run(&state.runtime);
    let (method, route) = label.split_once(' ').unwrap_or(("", label));
    runtime.emit_host_event(
        corvid_runtime::ROUTE_REQUEST_EVENT,
        serde_json::json!({ "method": method, "route": route }),
    );
    runtime
}

/// The answer to a request that runs no handler of its own and only records
/// what it decided (a person declining a held call, a call found past its
/// time or under an ended grant, a grant made or revoked), recorded as a run
/// of that request: its `route.request` under `label`, then each of
/// `traces`, and the answer names the run in `Corvid-Run`. A request that
/// recorded nothing is no run. A decision is recorded where it was made, as
/// a confirmed call's confirmation is recorded in the run of the request
/// that confirmed it; the held call's own run ended when its answer named it.
pub(super) fn answer_in_its_run(state: &ServeState, label: &str, traces: Vec<(&'static str, serde_json::Value)>, response: Response) -> Response {
    if traces.is_empty() {
        return response;
    }
    let opened = open_request_run(state, label);
    for (event, trace) in traces {
        opened.emit_host_event(event, trace);
    }
    with_run_header(state, &opened, response)
}


/// On an answer whose `Corvid-Run` was set for this request. The header
/// alone does not say so: an answer kept for a retried call carries the
/// first call's.
#[derive(Clone)]
struct NamesItsRun;

/// The response to a request, with its run id in `Corvid-Run` when the
/// program records its requests. An answer that names its run already is
/// left as it is: whoever named it sends the run on.
pub(super) fn with_run_header(state: &ServeState, runtime: &Runtime, response: Response) -> Response {
    if response.extensions().get::<NamesItsRun>().is_some() {
        return response;
    }
    let response = naming_its_run(state, runtime, response);
    match &state.request_traces {
        // The request's run is finished, or ends with the stream it
        // answers: send it to the declared collector, if any (lineage L4).
        Some(traces) => traces.export_when_sent(runtime.tracer().path().to_path_buf(), response),
        None => response,
    }
}

/// `response`, naming its run in `Corvid-Run` when the program records its
/// requests, for a run that has not ended yet.
pub(super) fn naming_its_run(state: &ServeState, runtime: &Runtime, mut response: Response) -> Response {
    if state.request_traces.is_some() {
        if let Ok(value) = axum::http::HeaderValue::from_str(runtime.tracer().run_id()) {
            response.headers_mut().insert(request_traces::RUN_HEADER, value);
        }
    }
    response.extensions_mut().insert(NamesItsRun);
    response
}

/// The request an approval holds, as one text
/// (`corvid_runtime::queue_approver::request_identity`), each argument in
/// its lossless encoding, an upload by its checksum
/// (`held_requests::identity_input`).
fn request_identity(label: &str, enforced: &EnforcedRouteActor, args: &[Value]) -> String {
    let input = super::held_requests::identity_input(args);
    corvid_runtime::queue_approver::request_identity(label, &enforced.actor.id, &input)
}

/// The approver a signed-in request to an entry point behind `@approval`
/// queues each `approve` by, for the request it holds; `None` for any
/// other request.
fn queue_approver(
    state: &ServeState,
    enforced: Option<&EnforcedRouteActor>,
    policy: Option<&corvid_ast::ApprovalSpec>,
    label: &str,
    args: &[Value],
) -> Option<QueueApprover> {
    let (enforced, policy) = (enforced?, policy?);
    Some(QueueApprover::new(
        state.approval_queue.clone(),
        ApprovalRequester {
            actor_id: enforced.actor.id.clone(),
            tenant_id: enforced.actor.tenant_id.clone(),
        },
        ApprovalQueuePolicy {
            route: label.to_string(),
            required_role: policy.role.clone(),
            risk_level: policy.risk.clone(),
            data_class: policy.data.clone(),
            expires_in_ms: policy.expires_ms,
            max_cost_usd: policy.max_cost_usd,
            irreversible: policy.irreversible,
        },
    ).for_request(request_identity(label, enforced, args)))
}

/// Before the handler runs: when the same request already waits for
/// approval, it is joined, and the outcome its run would have stopped with
/// is the `Err`, so nothing the handler does before its `approve` is done
/// again. Otherwise the request is reserved for this run, and `Ok` holds
/// the reservation, which ends when it is dropped; the same request sent
/// meanwhile waits for this run to end, then joins the approval it
/// reached (`corvid_runtime::request_run`). `Ok(None)` for a request that
/// cannot wait for approval. The request is named exactly as its
/// `approve` would name it. The wait is held to the time limit of the
/// request, whose run is `opened`: past it, the `Err` is that stop.
pub(super) async fn start_or_join(
    state: &ServeState,
    opened: &Runtime,
    enforced: Option<&EnforcedRouteActor>,
    policy: Option<&corvid_ast::ApprovalSpec>,
    label: &str,
    args: &[Value],
) -> Result<Option<StartedRun>, corvid_driver::RunError> {
    let Some(approver) = queue_approver(state, enforced, policy, label, args) else { return Ok(None) };
    loop {
        match request_run::start(&approver, &state.decider, state.approvals_dir.as_deref()) {
            RunStart::Run(started) => return Ok(started),
            RunStart::Stop(stopped) => {
                return Err(corvid_driver::RunError::Interp(corvid_vm::InterpError::new(
                    corvid_vm::InterpErrorKind::Runtime(stopped),
                    corvid_ast::Span::new(0, 0),
                )))
            }
            RunStart::Wait => {
                if let Some(late) = time_limit::late_before_it_ran(opened) {
                    return Err(late);
                }
                tokio::time::sleep(request_run::ASK_AGAIN_AFTER).await
            }
        }
    }
}

/// The runtime one request's handler runs on, recording to the request's
/// run `opened` ([`open_request_run`]). A signed-in request to a route or
/// an action with an `@approval(...)` policy queues each `approve` it
/// reaches under that policy, with the verified caller as requester; any
/// other request keeps the opened runtime, whose approver says no.
///
/// `args` are what the request passes its handler: with the route and
/// the person, they are the request an approval holds, so the same request
/// asked again while its approval waits joins it.
pub(super) fn runtime_in_run(
    state: &ServeState,
    opened: &Runtime,
    enforced: Option<&EnforcedRouteActor>,
    policy: Option<&corvid_ast::ApprovalSpec>,
    label: String,
    args: &[Value],
) -> Runtime {
    match queue_approver(state, enforced, policy, &label, args) {
        // What the request does before its first `approve` is recorded as
        // it goes, so each approval's run is served it and does none of it
        // again (`corvid_runtime::held_record`).
        Some(approver) => opened.with_approver(Arc::new(approver)).with_held_record(Arc::new(
            corvid_runtime::held_record::HeldRecord::first_run(
                state.held_requests.call_records(),
                corvid_runtime::held_record::fresh_key(),
            ),
        )),
        None => opened.clone(),
    }
}
