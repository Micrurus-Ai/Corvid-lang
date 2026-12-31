//! `POST /actions/<name>`: one endpoint per `action` declaration (B10-2).
//!
//! The order is the same for every caller: the action's `requires`
//! policy first (a missing or invalid session is `401`, too little
//! authority or a failed CSRF check `403`), then the call's run opened
//! (when the program records its requests), then the input decoded
//! through the action's types (a refused input is `400` naming the
//! field), then the `action` trace event, then the body. The body
//! never sees an unauthorized caller or an input its types refuse.
//!
//! The input's shape comes from `corvid_types::action_input`, the rule
//! the contract and OpenAPI publish: one parameter of a declared type is
//! the whole input, anything else is an object with one field per
//! parameter.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{on, MethodFilter, MethodRouter};
use axum::Json;
use corvid_ast::{HttpMethod, RouteResponseKind};
use corvid_driver::{run_ir_with_runtime, Value};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_runtime::activity::StreamEnded;
use corvid_runtime::streamed_result::StreamedResult;

pub(super) use crate::action_calls::{catalog_marking_durable, decode_json_input, ActionEndpoint};
use crate::action_calls::{decode_text_input, TextInputRefusal};
use crate::request_text::urlencoded_values;

use super::{
    bad_request, capture_pending_invocation_if_queued, enforce_route_policy, finish, open_request_run, start_or_join, runtime_in_run, with_run_header,
    reply_encoding, EnforcedRouteActor, ServeState,
};

/// One `(path, handler)` per declared action.
pub(super) fn endpoints(
    catalog: &[Arc<ActionEndpoint>],
) -> Vec<(String, MethodRouter<Arc<ServeState>>)> {
    catalog
        .iter()
        .map(|endpoint| {
            let endpoint = endpoint.clone();
            let path = endpoint.path.clone();
            let handler = on(
                MethodFilter::POST,
                move |State(state): State<Arc<ServeState>>, headers: axum::http::HeaderMap, body: Bytes| {
                    let endpoint = endpoint.clone();
                    async move { run_action(state, endpoint, headers, body).await }
                },
            );
            (path, handler)
        })
        .collect()
}

async fn run_action(
    state: Arc<ServeState>,
    endpoint: Arc<ActionEndpoint>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let answer = answer_action(&state, &endpoint, &headers, &body, "http").await;
    // A form a person submitted from a page gets a page back (B10-2b-5):
    // `303` to that page on success, or a page naming the refusal.
    if super::browser_form::wants_page(&headers) {
        let base = state.auth_context.as_ref().and_then(|ctx| ctx.public_base_url.as_deref());
        // What the program declares about the action, for the page: the
        // permissions its `requires` names, and the ways to sign in.
        let permissions: &[String] =
            state.ir.actions.iter().find(|declared| declared.name == endpoint.name).map_or(&[], |declared| &declared.policy.permissions);
        let ways = super::browser_form::ways_to_sign_in(&state);
        let facts = corvid_runtime::browser_answers::ActionFacts { permissions, ways: &ways };
        // The page the form came from: for a form drawn again after a
        // refusal, the page it was first on.
        let back = super::browser_form::posted_back(&headers, base, &endpoint.path, &body);
        // A refused value: the form comes back with what was typed.
        let answer = if answer.status() == StatusCode::BAD_REQUEST {
            match super::refused_form::answer(&state.ir, &endpoint, &body, answer, &back, &state.page_scripts).await {
                Ok(page) => return page,
                Err(answer) => answer,
            }
        } else {
            answer
        };
        return super::browser_form::page_answer(answer, back, &endpoint.name, &facts).await;
    }
    answer
}

pub(super) async fn answer_action(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    headers: &axum::http::HeaderMap,
    body: &Bytes,
    surface: &str,
) -> Response {
    // B11-3: an assistant presenting a person's grant. The call runs only
    // where the grant, the source and the person all agree: the grant
    // names the action at `allow`, the source offers it with `assistants:
    // allow`, and the person may call it now (checked fresh). A narrower
    // mode needs the person's confirmation, which `/mcp` asks for.
    if let Some(granted) = super::enforce_grant(state, &endpoint.policy, &endpoint.path, headers) {
        let (enforced, grant) = match granted {
            Ok(granted) => granted,
            Err(refused) => return refused,
        };
        let source = endpoint.assistants.as_ref().map(|line| line.mode);
        match (grant.mode_for(&endpoint.name), source) {
            (Some(corvid_runtime::DelegationMode::Allow), Some(corvid_ast::AssistantMode::Allow)) => {}
            (Some(_), Some(_)) => {
                return (StatusCode::FORBIDDEN, Json(corvid_runtime::assistant_answers::confirmation_required(&endpoint.name))).into_response();
            }
            _ => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(refusals::not_granted(&endpoint.name)),
                )
                    .into_response();
            }
        }
        // The call is a run from here, as on a built server, whose runner
        // opens it before the action's input is read.
        let opened = open_request_run(state, &action_label(endpoint));
        let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
        let inputs = match decode_input(endpoint, headers, body, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
            Ok(inputs) => inputs,
            Err(refused) => return refused_call(state, &opened, refused).await,
        };
        let surface = serde_json::json!({ "surface": "assistant", "mode": "allow", "delegation": grant.id, "label": grant.label });
        if endpoint.durable && !super::action_runs::prefers_async(headers) {
            return refused_call(state, &opened, super::action_runs::respond_async_required(endpoint)).await;
        }
        let actor = enforced.actor.id.clone();
        return answered_once(state, endpoint, Some(&actor), headers, body, opened, |opened| async move {
            if super::action_runs::prefers_async(headers) {
                return super::action_runs::start(state, endpoint, Some(&enforced), inputs, surface, opened);
            }
            execute_in_run(state, endpoint, Some(&enforced), inputs, surface, opened).await
        })
        .await;
    }
    // A plain form carries its CSRF token in the reserved field; the one
    // double-submit check reads it from the header either way.
    let policy_headers = super::browser_form::with_form_csrf(headers, body);
    let enforced = if endpoint.policy.requires_auth() {
        match enforce_route_policy(state, &endpoint.policy, HttpMethod::Post, &endpoint.path, &policy_headers) {
            Ok(enforced) => Some(enforced),
            Err(refused) => return refused,
        }
    } else {
        None
    };
    // The call is a run from here, as on a built server, whose runner opens
    // it before the action's input is read (`corvid_action_input`): an
    // input refused from here on is answered in that run, and its answer
    // names the run in `Corvid-Run`.
    let opened = open_request_run(state, &action_label(endpoint));
    let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let inputs = match decode_input(endpoint, headers, body, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
        Ok(inputs) => inputs,
        Err(refused) => return refused_call(state, &opened, refused).await,
    };
    // A durable action can wait hours, so it is called only for a run
    // receipt (durable action runs DR-1).
    if endpoint.durable && !super::action_runs::prefers_async(headers) {
        return refused_call(state, &opened, super::action_runs::respond_async_required(endpoint)).await;
    }
    let actor = enforced.as_ref().map(|enforced| enforced.actor.id.clone());
    answered_once(state, endpoint, actor.as_deref(), headers, body, opened, |opened| async move {
        // A caller who asked for a run receipt gets it once the run is
        // admitted; the action then runs as it would have (FP-2).
        if super::action_runs::prefers_async(headers) {
            return super::action_runs::start(state, endpoint, enforced.as_ref(), inputs, serde_json::json!({ "surface": surface }), opened);
        }
        execute_in_run(state, endpoint, enforced.as_ref(), inputs, serde_json::json!({ "surface": surface }), opened).await
    })
    .await
}

/// The label an action's call is recorded and answered under, as a built
/// server's route table names it: `POST /actions/<name>`.
pub(super) fn action_label(endpoint: &ActionEndpoint) -> String {
    format!("POST {}", endpoint.path)
}

/// A call refused in its run `opened` before the action ran: the run ends
/// with its status and public error code, and nothing the call sent
/// (`run_route::refused_in_run`), and the answer names the run.
async fn refused_call(state: &Arc<ServeState>, opened: &corvid_driver::Runtime, refusal: Response) -> Response {
    with_run_header(state, opened, super::run_route::refused_in_run(opened, refusal).await)
}

use corvid_public_json::action_input_refusals::{self as refusals, IDEMPOTENCY_KEY};
use corvid_runtime::answered_calls::RetryRefusal;

/// Run the action once per `Idempotency-Key` (retried action calls RA-1):
/// without the header, `run` simply runs. With it, the first call runs and
/// its answer is kept for the declared time; a retry from the same person,
/// to the same action, with the same key and input gets that answer,
/// marked `Idempotent-Replayed: true`. The same key with another input is
/// `422`, a retry while the first still runs `409`; a key on a program
/// that declares no `retries answered for:`, on an action that answers a
/// stream (sent as it is made, never kept), or on an action that needs no
/// sign-in (whose callers cannot be told apart), is `400`, so a client is
/// never told it is protected when it is not.
///
/// `opened` is the call's run: `run` is handed it, and an answer given
/// without running (a refusal or a kept answer) names it, as a built
/// server's answer names its run whatever it answers.
async fn answered_once<Run, Ran>(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    actor: Option<&str>,
    headers: &axum::http::HeaderMap,
    body: &Bytes,
    opened: corvid_driver::Runtime,
    run: Run,
) -> Response
where
    Run: FnOnce(corvid_driver::Runtime) -> Ran,
    Ran: std::future::Future<Output = Response>,
{
    let Some(key) = headers.get(IDEMPOTENCY_KEY) else { return run(opened).await };
    let refuse = |status: StatusCode, error: &str, detail: String| {
        (status, Json(serde_json::json!({ "error": error, "detail": detail }))).into_response()
    };
    let Some(calls) = &state.answered_calls else {
        return refused_call(state, &opened, refuse(StatusCode::BAD_REQUEST, refusals::RETRIES_NOT_DECLARED.0, refusals::RETRIES_NOT_DECLARED.1.into())).await;
    };
    // A stream is sent as it is made, and is not kept to be sent again, so
    // a keyed call to an action that answers one is refused before it runs
    // or is admitted, in the words a built server refuses it with.
    if endpoint.streams {
        return refused_call(state, &opened, refused(RetryRefusal::KeyOnAStream)).await;
    }
    let content_type = headers.get(axum::http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    // The run the answer names if the call stops part way: this call's,
    // when the program records its requests, as its answer names it
    // (`with_run_header`).
    let named_run = state.request_traces.is_some().then(|| opened.tracer().run_id().to_string());
    let call = match calls.admit(actor, &endpoint.name, key.as_bytes(), content_type, body, named_run.as_deref(), corvid_runtime::tracing::now_ms()) {
        Ok(corvid_runtime::answered_calls::Admitted::First(call)) => call,
        // A kept answer is given again, not refused, whatever it says.
        Ok(corvid_runtime::answered_calls::Admitted::Answered(kept)) => return with_run_header(state, &opened, replayed(kept)),
        // A store that failed answers 500, and one busy for the whole wait
        // 503 with the call not run: neither is a refusal, and neither is
        // recorded as one.
        Err(refusal) => {
            if let Some(cause) = refusal.cause() {
                super::public_failure::log_internal_failure(&format!("POST /actions/{}", endpoint.name), corvid_runtime::answered_calls::STORE_FAILED.0, cause);
            }
            return refused_call(state, &opened, refused(refusal)).await;
        }
    };
    // While the call runs, say so to the store, so however long it runs a
    // retry is told it still runs and the action is not started again
    // beside it, as a built server's runner says it. Saying ends with the
    // call, also when the call is dropped part way because its caller left
    // (the guard ends it as it is dropped), so such a call is heard from no
    // more.
    let _saying = StopOnDrop({
        let (calls, call) = (calls.clone(), call.clone());
        tokio::spawn(async move {
            let mut every = tokio::time::interval(calls.still_running_every());
            every.tick().await;
            loop {
                every.tick().await;
                // The store may wait for another writer: off the server's
                // own workers.
                let (calls, call) = (calls.clone(), call.clone());
                let _ = tokio::task::spawn_blocking(move || calls.still_running(&call, corvid_runtime::tracing::now_ms())).await;
            }
        })
    });
    // A call dropped before it answers was stopped because its caller
    // left: the guard keeps the answer for a call that stopped part way,
    // so a retry is told at once, as a built server keeps it when it stops
    // the runner.
    let stopping = KeepStoppedOnDrop(Some((calls.clone(), call.clone(), named_run)));
    let answer = run(opened).await;
    stopping.answered();
    let (parts, response_body) = answer.into_parts();
    let bytes = match axum::body::to_bytes(response_body, usize::MAX).await {
        Ok(bytes) => bytes,
        Err(problem) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "answer_unreadable", problem.to_string()),
    };
    let kept = corvid_runtime::answered_calls::KeptAnswer {
        status: parts.status.as_u16(),
        headers: parts
            .headers
            .iter()
            .filter(|(name, _)| corvid_runtime::answered_calls::keeps_header(name.as_str()))
            .filter_map(|(name, value)| value.to_str().ok().map(|value| (name.to_string(), value.to_string())))
            .collect(),
        body: bytes.to_vec(),
    };
    if let Err(problem) = calls.answer(&call.actor, &call.action, &call.key, &kept, corvid_runtime::tracing::now_ms()) {
        say!("corvid serve: an answer could not be kept for retries: {problem}");
    }
    Response::from_parts(parts, axum::body::Body::from(bytes))
}

/// A keyed call refused before it runs, with the status and words both
/// servers give it.
fn refused(refusal: RetryRefusal) -> Response {
    (StatusCode::from_u16(refusal.status()).unwrap_or(StatusCode::BAD_REQUEST), Json(refusal.body())).into_response()
}

/// A kept answer given back to a retry, marked as one.
fn replayed(kept: corvid_runtime::answered_calls::KeptAnswer) -> Response {
    let mut response = Response::new(axum::body::Body::from(kept.body));
    *response.status_mut() = StatusCode::from_u16(kept.status).unwrap_or(StatusCode::OK);
    for (name, value) in kept.headers {
        if let (Ok(name), Ok(value)) = (axum::http::HeaderName::try_from(name), axum::http::HeaderValue::try_from(value)) {
            response.headers_mut().append(name, value);
        }
    }
    response.headers_mut().insert(corvid_runtime::answered_calls::REPLAYED_HEADER, axum::http::HeaderValue::from_static("true"));
    response
}

/// Run an action with its decoded inputs, the same way for every surface:
/// each caller parameter takes the verified actor, the `action` trace
/// event records the surface, and the reply follows the route answers.
/// Startup refused an action that reads its caller without a sign-in.
pub(super) async fn execute(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: Option<&EnforcedRouteActor>,
    inputs: Vec<Value>,
    trace: serde_json::Value,
) -> Response {
    execute_in_run(state, endpoint, enforced, inputs, trace, open_request_run(state, &action_label(endpoint))).await
}

/// [`execute`], for a call the person confirmed for their assistant. The
/// confirmation belongs to the call it confirmed, so it is recorded in the
/// call's run, before the call itself, where a built server records it
/// (`corvid_action_begin`).
pub(super) async fn execute_confirmed(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: &EnforcedRouteActor,
    inputs: Vec<Value>,
    trace: serde_json::Value,
    (event, confirmation): (&str, serde_json::Value),
) -> Response {
    let opened = open_request_run(state, &action_label(endpoint));
    opened.emit_host_event(event, confirmation);
    execute_in_run(state, endpoint, Some(enforced), inputs, trace, opened).await
}

/// [`execute`], in the call's run `opened`, opened before its input was
/// read ([`open_request_run`]).
async fn execute_in_run(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: Option<&EnforcedRouteActor>,
    inputs: Vec<Value>,
    trace: serde_json::Value,
    opened: corvid_driver::Runtime,
) -> Response {
    // The input is read, so the call's clock starts.
    let opened = super::time_limit::limited(&opened, super::time_limit::of_handler(&state.ir, &endpoint.agent));
    let endpoint = state.action_catalog.iter().find(|declared| declared.name == endpoint.name).cloned().expect("every call is to a declared action");
    let label = action_label(&endpoint);
    let (serving, enforced, runtime) = (state.clone(), enforced.cloned(), opened.clone());
    let answering = async move {
        // The caller reads the reply as it comes, a stream item by item.
        match run_with(&serving, &endpoint, enforced.as_ref(), inputs, trace, None, None, runtime).await {
            Ran::Ended { response, .. } => response,
            Ran::Waiting { .. } => unreachable!("a run outside a durable job never waits"),
        }
    };
    super::time_limit::answer_in_time(state, &label, &opened, answering).await
}

/// [`execute`], in the call's run `opened`, with the run's fan-out
/// reporting live to `progress` when a caller follows it (live fan-out
/// progress FP-2), and how the run ended. The reply is read to its end
/// first, so an action that answered a stream has ended with its stream.
pub(super) async fn run_admitted(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: Option<&EnforcedRouteActor>,
    inputs: Vec<Value>,
    trace: serde_json::Value,
    progress: Option<Arc<corvid_runtime::run_progress::RunProgress>>,
    opened: corvid_driver::Runtime,
) -> (Response, corvid_runtime::run_progress::RunState) {
    match settled(run_with(state, endpoint, enforced, inputs, trace, progress, None, opened).await).await {
        JobRun::Ended { response, ended, .. } => (response, ended),
        // Only a run in a durable job waits; `run_with` reports none here.
        JobRun::Waiting { .. } => unreachable!("a run outside a durable job never waits"),
    }
}

/// How a run ended: when its action returned, or, for an action that
/// answered a stream, when that stream ended, which its reply's end hook
/// hears.
enum RunEnd {
    Returned(corvid_runtime::run_progress::RunState),
    WithStream(Arc<std::sync::Mutex<StreamHeard>>),
}

/// What a run hears of the stream its action answered, as the stream sends
/// it: the items it keeps for its result, and how the stream ended with how
/// many items it sent, the same report the call's record is written from.
struct StreamHeard {
    kept: StreamedResult,
    ended: Option<(StreamEnded, u64)>,
}

/// A streamed run's result, in its own words, carried on its settled reply
/// (`docs/proposals/a-streamed-runs-result-in-its-own-words.md`).
#[derive(Clone)]
pub(super) struct StreamedRunResult(pub(super) serde_json::Value);

/// A run of an action, before its reply is read.
enum Ran {
    Ended { response: Response, ended: RunEnd, failed_to_run: bool },
    Waiting { until_ms: u64, reason: String },
}

/// `ran`, its reply read to its end when it answered a stream, and so with
/// the state it ended in. A stream is read to its end whatever its size, so
/// it ends by its own last event, never cut off by the run. Its reply is
/// then its result in its own words ([`StreamedRunResult`]): the items
/// kept, how many were sent, and how it ended. One whose end was never
/// heard did not complete, so it is failed.
async fn settled(ran: Ran) -> JobRun {
    match ran {
        Ran::Waiting { until_ms, reason } => JobRun::Waiting { until_ms, reason },
        Ran::Ended { response, ended: RunEnd::Returned(ended), failed_to_run } => JobRun::Ended { response, ended, failed_to_run },
        Ran::Ended { response, ended: RunEnd::WithStream(heard), failed_to_run } => {
            let (mut parts, body) = response.into_parts();
            // The events are already kept as items; their text is let go.
            let mut events = body.into_data_stream();
            while let Some(chunk) = futures::StreamExt::next(&mut events).await {
                if chunk.is_err() {
                    break;
                }
            }
            drop(events);
            let heard = std::mem::replace(&mut *heard.lock().unwrap(), StreamHeard { kept: StreamedResult::new(), ended: None });
            let (end, items_sent) = heard.ended.unwrap_or((StreamEnded::Failed { detail: corvid_runtime::streamed_result::STREAM_ENDED_UNSAID.into() }, 0));
            let ended = end.run_state();
            parts.headers.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("application/json"));
            parts.headers.remove(axum::http::header::CONTENT_LENGTH);
            parts.extensions.insert(StreamedRunResult(heard.kept.finish(&end, items_sent)));
            JobRun::Ended { response: Response::from_parts(parts, axum::body::Body::empty()), ended, failed_to_run }
        }
    }
}

/// How a run of an action inside a durable job came out: it ended, with
/// its reply, or it is waiting for a provider until a time (durable action
/// runs DR-2).
pub(super) enum JobRun {
    /// `failed_to_run`: the run did not finish (a provider down, a runtime
    /// error), as against an action that answered, its declared error
    /// result included. Only a run that failed to run is retried.
    Ended { response: Response, ended: corvid_runtime::run_progress::RunState, failed_to_run: bool },
    Waiting { until_ms: u64, reason: String },
}

/// Run an action as one run of the durable job `job_id` in `queue`, for the
/// person `enforced`, through the path every action call takes, with its
/// calls journaled to the job (durable action runs DR-2).
pub(super) async fn run_admitted_in_job(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: &EnforcedRouteActor,
    inputs: Vec<Value>,
    trace: serde_json::Value,
    queue: Arc<corvid_runtime::queue::DurableQueueRuntime>,
    job_id: String,
    progress: Arc<corvid_runtime::run_progress::RunProgress>,
) -> JobRun {
    // Each run of a job is a run of its own.
    let opened = open_request_run(state, &action_label(endpoint));
    settled(run_with(state, endpoint, Some(enforced), inputs, trace, Some(progress), Some((queue, job_id)), opened).await).await
}

/// Run the action in its run `opened`, which every answer from here names.
#[allow(clippy::too_many_arguments)]
async fn run_with(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: Option<&EnforcedRouteActor>,
    inputs: Vec<Value>,
    trace: serde_json::Value,
    progress: Option<Arc<corvid_runtime::run_progress::RunProgress>>,
    job: Option<(Arc<corvid_runtime::queue::DurableQueueRuntime>, String)>,
    opened: corvid_driver::Runtime,
) -> Ran {
    // The call's record (agent activity AA-1): a confirmed assistant call
    // already has one, made when it was proposed; any other call for a
    // signed-in person starts one now.
    let activity = enforced.and_then(|enforced| match trace["activity"].as_str() {
        Some(id) => Some(id.to_string()),
        None => super::activity_log::begin(state, endpoint, enforced, &inputs, &trace),
    });
    let mut inputs = inputs.into_iter();
    let args: Vec<Value> = endpoint
        .callers
        .iter()
        .map(|caller| match (caller, enforced) {
            (true, Some(enforced)) => enforced.value.clone(),
            _ => inputs.next().unwrap_or(Value::Nothing),
        })
        .collect();
    let mut event = serde_json::json!({
        "action": endpoint.name,
        "actor": enforced.map(|e| e.actor.id.clone()),
        "tenant": enforced.map(|e| e.actor.tenant_id.clone()),
    });
    if let (Some(event), Some(extra)) = (event.as_object_mut(), trace.as_object()) {
        event.extend(extra.clone());
    }
    // Recorded in the call's run, where a built server records it.
    opened.emit_host_event("action", event);
    let route = action_label(endpoint);
    // A plain call belongs to its caller's connection: if the caller leaves
    // before it is answered, this run is dropped at its next step and the
    // record says so. A run with a receipt, and a durable job's, are bound
    // to the person, not to a connection.
    let plain_call = progress.is_none() && job.is_none();
    let until_answered = super::activity_log::UntilAnswered::watch(state, activity.as_deref().filter(|_| plain_call), &route);
    // Kept until the call is answered: the same request sent meanwhile
    // waits, then joins the approval this run reaches.
    let (joined, _running) = match start_or_join(state, &opened, enforced, endpoint.approval.as_ref(), &route, &args).await {
        Ok(running) => (None, running),
        Err(stopped) => (Some(stopped), None),
    };
    let runtime = runtime_in_run(state, &opened, enforced, endpoint.approval.as_ref(), route.clone(), &args);
    let cancel_asked = progress.clone();
    // A run, one followed through `progress`, keeps a stream's items for
    // its result; a plain call's caller reads them from the stream.
    let keeps_items = progress.is_some();
    let runtime = match progress {
        Some(progress) => runtime.with_run_progress(progress),
        None => runtime,
    };
    let in_job = job.is_some();
    let runtime = match job {
        Some((queue, job_id)) => runtime.with_durable_job(queue, job_id),
        None => runtime,
    };
    // A reversible action's run records the rows it changes, so the person
    // can undo it (agent activity AA-2).
    let change_log = (endpoint.reversible && activity.is_some()).then(corvid_runtime::change_log::ChangeLog::new);
    let runtime = match &change_log {
        Some(log) => runtime.with_change_log(log.clone()),
        None => runtime,
    };
    // The run's own model calls, so its record says what it cost.
    let spent = corvid_runtime::LlmUsageLedger::new();
    let runtime = runtime.with_run_usage(spent.clone());
    // The same request already waiting for approval is joined, and nothing
    // runs: the work before its `approve` is never done a second time.
    let outcome = match joined {
        Some(stopped) => Err(stopped),
        None => run_ir_with_runtime(&state.ir, Some(&endpoint.agent), args.clone(), &runtime).await,
    };
    // A stream's model calls are made as it is sent, so its run is charged
    // when the stream ends; every other run, now, however it ended.
    if !matches!(&outcome, Ok(Value::Stream(_))) {
        super::activity_log::charge(state, activity.as_deref(), &spent);
    }
    // A run its person asked to stop that did not finish first ends
    // cancelled (cancel a run CR-1), here, for every kind of run: its
    // answer, its record and the server's log all say so, never `failed`.
    if super::action_runs::stopped_by_person(cancel_asked.as_deref(), &outcome) {
        super::activity_log::stopped_by_person(state, activity.as_deref());
        let response = super::action_runs::stopped_response(&route);
        return Ran::Ended {
            response: with_run_header(state, &runtime, response),
            ended: RunEnd::Returned(corvid_runtime::run_progress::RunState::Cancelled),
            failed_to_run: false,
        };
    }
    // A run in a durable job that waits on a provider has not ended: its
    // activity continues on its next run.
    if in_job {
        if let Err(corvid_driver::RunError::Interp(error)) = &outcome {
            if let corvid_vm::InterpErrorKind::Runtime(corvid_runtime::RuntimeError::JobWaiting { until_ms, reason }) = &error.kind {
                return Ran::Waiting { until_ms: *until_ms, reason: reason.clone() };
            }
        }
    }
    let ended = super::action_runs::ended_state(&outcome);
    let failed_to_run = outcome.is_err();
    // A stream's record is written when the stream ends, not now.
    let streamed = matches!(&outcome, Ok(Value::Stream(_)));
    if !streamed {
        super::activity_log::ran(state, activity.as_deref(), &endpoint.agent, &outcome);
    }
    if let (Some(id), Some(log)) = (activity.as_deref(), &change_log) {
        super::activity_log::changed(state, id, &outcome, log);
    }
    capture_pending_invocation_if_queued(state, &runtime, &endpoint.agent, &args, &outcome);
    let returned_error = matches!(&outcome, Ok(value) if super::reply::returned_an_error(value));
    let reply = reply_encoding(state, &endpoint.agent);
    let (mut response, ended) = match outcome {
        Ok(Value::Stream(stream)) => {
            let stream_ty = reply.ty.clone();
            // One end of the stream ends both the call's record and its run.
            let heard = Arc::new(std::sync::Mutex::new(StreamHeard { kept: StreamedResult::new(), ended: None }));
            let hears = heard.clone();
            let record = super::activity_log::stream_ends(state, activity, cancel_asked.clone(), spent);
            let on_end: super::route_stream::OnStreamEnd = Box::new(move |end: StreamEnded, items_sent| {
                hears.lock().unwrap().ended = Some((end.clone(), items_sent));
                if let Some(record) = record {
                    record(end, items_sent);
                }
            });
            // A run keeps the items for its result; a caller reading the
            // stream itself has them already.
            let on_item: Option<super::route_stream::OnStreamItem> = keeps_items.then(|| {
                let keeps = heard.clone();
                Box::new(move |item: &serde_json::Value| keeps.lock().unwrap().kept.keep(item)) as super::route_stream::OnStreamItem
            });
            let response = super::route_stream::route_stream_response(stream, &stream_ty, reply, route, on_item, Some(on_end), cancel_asked.clone(), runtime.request_stop().cloned());
            (response, RunEnd::WithStream(heard))
        }
        // The action ran and refused: `finish` answers with the status its
        // declared error type gives, as it answers a route's.
        // An action's input is its request's body, however it was sent.
        outcome => (
            finish(outcome, corvid_public_json::refused_input::Sent::ActionParameter, None, RouteResponseKind::Json, &state.page_scripts, None, false, reply, route, None),
            RunEnd::Returned(ended),
        ),
    };
    // A returned refusal is drawn as a refused input is, not as an error
    // the action returned.
    if returned_error && response.extensions().get::<super::reply::AnsweredAsRefusedInput>().is_none() {
        response.extensions_mut().insert(super::browser_form::ReturnedError);
    }
    until_answered.answered();
    Ran::Ended { response: with_run_header(state, &runtime, response), ended, failed_to_run }
}

/// The action's arguments, in declaration order, from a JSON or form body.
fn decode_input(
    endpoint: &ActionEndpoint,
    headers: &axum::http::HeaderMap,
    body: &[u8],
    types_by_id: &HashMap<DefId, &IrType>,
    rules: crate::action_calls::Rules<'_>,
) -> Result<Vec<Value>, Response> {
    let media_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match media_type.as_str() {
        "application/json" => {
            // Read keeping each number's text, so a refused number is
            // answered as it was sent.
            let sent = if body.is_empty() && endpoint.params.is_empty() {
                corvid_public_json::sent_json::SentJson::from_value(serde_json::json!({}))
            } else {
                corvid_public_json::sent_json::SentJson::read(body).map_err(|e| bad_request("invalid_json", &e.to_string()))?
            };
            crate::action_calls::sent_json_input_or_refusal(endpoint, &sent, types_by_id, rules)
                .map_err(|refused| super::plain_answers::json_text_answer(StatusCode::BAD_REQUEST, refused.to_json_text()))
        }
        "application/x-www-form-urlencoded" => {
            let text = std::str::from_utf8(body).map_err(|_| bad_request("invalid_form", "form body must be UTF-8"))?;
            let mut given = urlencoded_values(text).map_err(|err| bad_request("invalid_form", &err))?;
            // The CSRF field and the form's number are the form's, not the
            // action's input; no action input may take either name.
            corvid_types::action_input::leave_out_form_own_fields(&mut given);
            decode_text_input(endpoint, &given, types_by_id, corvid_public_json::refused_input::Sent::ActionForm, rules).map_err(|refusal| match refusal {
                TextInputRefusal::Unsupported(detail) => unsupported(&detail),
                TextInputRefusal::RefusedFields(refused) => super::plain_answers::json_text_answer(StatusCode::BAD_REQUEST, refused.to_json_text()),
                TextInputRefusal::RuleRefused(body) => (StatusCode::BAD_REQUEST, Json(body)).into_response(),
            })
        }
        _ => Err(unsupported(refusals::EXPECTED_MEDIA_TYPES)),
    }
}

fn unsupported(detail: &str) -> Response {
    (
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        Json(refusals::unsupported_media_type(detail)),
    )
        .into_response()
}

/// Keeps the answer for a call that stopped part way when dropped before
/// [`Self::answered`]: the call's work was dropped because its caller left.
struct KeepStoppedOnDrop(Option<(Arc<corvid_runtime::answered_calls::AnsweredCalls>, corvid_runtime::answered_calls::KeptCall, Option<String>)>);

impl KeepStoppedOnDrop {
    /// The call answered: its own answer is kept, not this one.
    fn answered(mut self) {
        self.0 = None;
    }
}

impl Drop for KeepStoppedOnDrop {
    fn drop(&mut self) {
        let Some((calls, call, run)) = self.0.take() else { return };
        // The store may wait for another writer: off the server's own
        // workers. Dropped outside a runtime, it is written here.
        let keep = move || {
            if let Err(problem) = calls.stopped(&call, run.as_deref(), corvid_runtime::tracing::now_ms()) {
                say!("corvid serve: the answer for a call stopped part way could not be kept for retries: {problem}");
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => drop(handle.spawn_blocking(keep)),
            Err(_) => keep(),
        }
    }
}

/// A task that ends when this is dropped, however the future holding it
/// ends.
struct StopOnDrop(tokio::task::JoinHandle<()>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
