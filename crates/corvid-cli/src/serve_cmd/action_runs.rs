//! Live progress for an action that fans out (live fan-out progress FP-2,
//! FP-3).
//!
//! A caller opts in by sending `Prefer: respond-async` on the ordinary action
//! POST. Every check the action takes runs as before: input, CSRF, the
//! action's permissions, assistant grants. Then the run is admitted, its
//! handle is allocated before it is dispatched, and the POST answers `202`
//! with a receipt:
//!
//! ```json
//! {"kind":"action_run","run":"r…","progress":"/runs/r…/progress"}
//! ```
//!
//! with the status URL, `/runs/<run>`, in `Location`. The action runs once,
//! on its own task, with its fan-out reporting to the run's
//! [`RunProgress`]. Two reads follow it, each authorized afresh against the
//! action's own policy and bound to the caller who started the run:
//!
//! - `GET /runs/<run>`: the run's state, its groups' counts, and at the end
//!   the action's declared result, as its ordinary reply would have carried
//!   it. A run of an action that answers a stream is `running` until the
//!   stream ends, and ends as the stream did; its result is the stream in
//!   JSON: the items, how many were sent, and how it ended.
//! - `GET /runs/<run>/progress`: Server-Sent Events, one `progress` event per
//!   snapshot, the current one first, a final one carrying `succeeded` or
//!   `failed`, then the stream closes. Access is checked again every second
//!   even when nothing changes, so a revoked session or role ends delivery
//!   while idle.
//!
//! Reading never runs the action: a reconnect reads the same run. Holding a
//! run's ID grants nothing. A run lives in memory, so a restart loses it; a
//! finished run is kept for [`FINISHED_RUN_RETENTION_MS`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response, Sse};
use axum::Json;
use corvid_runtime::run_progress::{ProgressSnapshot, RunProgress, RunState};
use corvid_vm::Value;

use super::actions::ActionEndpoint;
use super::{EnforcedRouteActor, HttpMethod, ServeState};

/// How long a finished run stays readable, so a page that reconnects late
/// still reads its outcome.
/// The routes the reads are served at, which the contract advertises
/// (`ContractActionProgress::served`); a test holds the two together.
pub(super) const STATUS_ROUTE: &str = "/runs/:run";
pub(super) const PROGRESS_ROUTE: &str = "/runs/:run/progress";
pub(super) const CANCEL_ROUTE: &str = "/runs/:run/cancel";

/// What a cancelled run answers in its status read (cancel a run CR-1).
pub(super) fn cancelled_result() -> serde_json::Value {
    serde_json::json!({ "error": "cancelled", "detail": "the person who started this run cancelled it" })
}

/// Whether a run ended because the person who started it cancelled it
/// (cancel a run CR-1): they asked, through `progress`, and it did not
/// succeed first. A run that finished before it reached a call that could
/// stop keeps its result.
pub(super) fn stopped_by_person<E>(progress: Option<&RunProgress>, outcome: &Result<Value, E>) -> bool {
    progress.is_some_and(RunProgress::cancel_requested) && ended_state(outcome) != RunState::Succeeded
}

/// The answer of a run its person cancelled, with the plain line the
/// server's log keeps for it: the person stopped it, and nothing failed.
pub(super) fn stopped_response(route: &str) -> Response {
    log_stopped(route);
    let status = StatusCode::from_u16(CANCELLED_STATUS).unwrap_or(StatusCode::OK);
    (status, Json(cancelled_result())).into_response()
}

/// The line the server's log keeps for a run of `route` its person
/// cancelled, whether it stopped at a call or part-way through its stream:
/// the person stopped it, and nothing failed.
pub(super) fn log_stopped(route: &str) {
    eprintln!("corvid serve: {route}: stopped, because the person who started the run cancelled it");
}

/// Whether a run's stream that ended `ended` was stopped by the person who
/// started the run (cancel a run CR-1): they asked, through `progress`, and
/// the stream did not complete first. The one rule for the stream's record
/// and the server's log.
pub(super) fn stream_stopped_by_person(progress: Option<&RunProgress>, ended: &corvid_runtime::activity::StreamEnded) -> bool {
    progress.is_some_and(RunProgress::cancel_requested) && *ended != corvid_runtime::activity::StreamEnded::Completed
}

/// The HTTP status a cancelled run's result carries.
pub(super) const CANCELLED_STATUS: u16 = 499;

pub(super) const FINISHED_RUN_RETENTION_MS: u64 = 15 * 60 * 1000;

/// How often a live subscription rechecks access while nothing changes.
const ACCESS_RECHECK: Duration = Duration::from_secs(1);

/// One admitted run: who started it, what it is doing, and how it ended.
pub(super) struct ActionRun {
    id: String,
    action: Arc<ActionEndpoint>,
    actor_id: String,
    tenant_id: String,
    progress: Arc<RunProgress>,
    result: Mutex<Option<RunResult>>,
}

/// A finished run's reply, as the synchronous POST would have answered.
#[derive(Clone)]
struct RunResult {
    status: u16,
    body: serde_json::Value,
    ended_ms: u64,
}

/// The runs a server holds, by ID.
pub(super) type Runs = Arc<Mutex<HashMap<String, Arc<ActionRun>>>>;

/// Whether the caller asked for a run receipt instead of waiting for the
/// result: a `Prefer` header carrying `respond-async`.
pub(super) fn prefers_async(headers: &HeaderMap) -> bool {
    headers.get_all("prefer").iter().filter_map(|value| value.to_str().ok()).any(|value| {
        value.split(',').any(|preference| preference.split(';').next().is_some_and(|token| token.trim().eq_ignore_ascii_case("respond-async")))
    })
}

/// The refusal of a plain POST to a durable action (durable action runs
/// DR-1): it can wait hours, so it is called only for a run receipt.
pub(super) fn respond_async_required(endpoint: &ActionEndpoint) -> Response {
    refusal(
        StatusCode::CONFLICT,
        "respond_async_required",
        format!("`{}` runs as a durable job and can wait hours for a provider's batch: call it with `Prefer: respond-async` for a run receipt, then read the run", endpoint.name),
    )
}

/// Admit a run of `endpoint` for `enforced`, already authorized and with its
/// inputs decoded, and answer `202` with its receipt. A run is bound to the
/// person who starts it, so an action that runs without a sign-in has no one
/// to bind it to, and is refused.
///
/// `opened` is the call's run, in which its input was read. A transient
/// run goes on in it, and it ends with that run. A refusal, and a durable
/// job's receipt, name it and end it; each run of a durable job is a run
/// of its own.
pub(super) fn start(
    state: &Arc<ServeState>,
    endpoint: &ActionEndpoint,
    enforced: Option<&EnforcedRouteActor>,
    inputs: Vec<Value>,
    trace: serde_json::Value,
    opened: corvid_driver::Runtime,
) -> Response {
    let Some(enforced) = enforced else {
        return super::with_run_header(state, &opened, refusal(
            StatusCode::BAD_REQUEST,
            "respond_async_needs_sign_in",
            format!("`{}` runs without a sign-in, so a run receipt would have no one to bind it to; call it without `Prefer: respond-async`", endpoint.name),
        ));
    };
    let Some(action) = state.action_catalog.iter().find(|candidate| candidate.name == endpoint.name).cloned() else {
        return super::with_run_header(state, &opened, refusal(StatusCode::NOT_FOUND, "unknown_action", format!("no action `{}`", endpoint.name)));
    };
    // A durable action's run is a durable job (durable action runs DR-2);
    // startup guaranteed the queue exists for it.
    if action.durable {
        let answer = match &state.durable_runs {
            Some(runs) => super::durable_runs::start(state, runs, &action, enforced, inputs, &trace),
            None => refusal(StatusCode::SERVICE_UNAVAILABLE, "durable_queue_unavailable", "this server keeps no durable runs".into()),
        };
        return super::with_run_header(state, &opened, answer);
    }
    let id = format!("r{}", crate::serve_auth::pkce::random_token());
    let progress = RunProgress::new(id.clone());
    let run = Arc::new(ActionRun {
        id: id.clone(),
        action: action.clone(),
        actor_id: enforced.actor.id.clone(),
        tenant_id: enforced.actor.tenant_id.clone(),
        progress: progress.clone(),
        result: Mutex::new(None),
    });
    {
        let mut runs = state.action_runs.lock().unwrap();
        let now = super::epoch_ms();
        runs.retain(|_, held| held.result.lock().unwrap().as_ref().map_or(true, |ended| now.saturating_sub(ended.ended_ms) < FINISHED_RUN_RETENTION_MS));
        runs.insert(id.clone(), run.clone());
    }
    let task_state = state.clone();
    let enforced = enforced.clone();
    tokio::spawn(async move {
        let (response, ended) =
            super::actions::run_admitted(&task_state, &action, Some(&enforced), inputs, trace, Some(progress.clone()), opened).await;
        let (status, body) = reply_result(response).await;
        // A run asked to stop that did not finish first ends cancelled (cancel
        // a run CR-1); one that finished first keeps its result. The run's
        // record and log were written where it stopped (`actions::run_with`).
        let (status, body, ended) = if progress.cancel_requested() && ended != corvid_runtime::run_progress::RunState::Succeeded {
            (CANCELLED_STATUS, cancelled_result(), corvid_runtime::run_progress::RunState::Cancelled)
        } else {
            (status, body, ended)
        };
        *run.result.lock().unwrap() = Some(RunResult { status, body, ended_ms: super::epoch_ms() });
        // The final snapshot goes out after the result is stored, so a
        // subscriber told the run ended reads its result at once.
        progress.finish(ended);
    });
    receipt(&id)
}

/// A finished run's result from its settled reply: the reply's status, and
/// its body as JSON. A streamed run's body is its result in its own words
/// (`actions::StreamedRunResult`), whatever the stream's size; any other
/// reply is kept as `corvid_runtime::kept_answer` keeps it: up to its
/// limit, and past it said not kept, with its size, never an empty body
/// given as the answer. The one reading for transient and durable runs
/// alike.
pub(super) async fn reply_result(response: Response) -> (u16, serde_json::Value) {
    use futures::StreamExt;
    let status = response.status().as_u16();
    if let Some(streamed) = response.extensions().get::<super::actions::StreamedRunResult>() {
        return (status, streamed.0.clone());
    }
    let mut answer = corvid_runtime::kept_answer::KeptAnswer::new();
    let mut parts = response.into_body().into_data_stream();
    while let Some(part) = parts.next().await {
        match part {
            Ok(part) => answer.keep(&part),
            Err(_) => return (status, answer.unread()),
        }
    }
    (status, answer.finish())
}

/// The `202` run receipt for run `id`, the same for every run: its progress
/// URL, and its status URL in `Location`.
pub(super) fn receipt(id: &str) -> Response {
    let status_url = format!("/runs/{id}");
    let mut response = (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "kind": "action_run", "run": id, "progress": format!("{status_url}/progress") })),
    )
        .into_response();
    let headers = response.headers_mut();
    if let Ok(location) = status_url.parse() {
        headers.insert(header::LOCATION, location);
    }
    private(headers);
    response
}

/// `GET /runs/<run>`: the run's state and counts, and its result once it
/// ended.
pub(super) async fn status(State(state): State<Arc<ServeState>>, Path(run): Path<String>, headers: HeaderMap) -> Response {
    if !state.action_runs.lock().unwrap().contains_key(&run) {
        if let Some(readable) = super::durable_runs::readable(&state, &run, &headers) {
            return match readable {
                Ok((runs, durable)) => super::durable_runs::status(&runs, &durable),
                Err(refused) => refused,
            };
        }
    }
    let run = match authorized_run(&state, &run, &headers, HttpMethod::Get) {
        Ok(run) => run,
        Err(refused) => return refused,
    };
    let mut response = Json(run_status(&run)).into_response();
    private(response.headers_mut());
    response
}

/// What a status read answers for `run`: its snapshot, its action, and its
/// result once it ended.
fn run_status(run: &ActionRun) -> serde_json::Value {
    let snapshot = run.progress.snapshot();
    let result = run.result.lock().unwrap().clone();
    let mut body = serde_json::to_value(&snapshot).unwrap_or_default();
    if let (Some(object), Some(result)) = (body.as_object_mut(), result) {
        object.insert("result".into(), serde_json::json!({ "status": result.status, "body": result.body }));
    }
    if let Some(object) = body.as_object_mut() {
        object.insert("action".into(), serde_json::Value::String(run.action.name.clone()));
    }
    body
}

/// `POST /runs/<run>/cancel` (cancel a run CR-1): stop a run, allowed to
/// exactly who may read it, a session's request carrying its CSRF token.
/// A run still going answers `202` with its status while it stops at its
/// next call; one that already ended answers `200` with its final status,
/// unchanged. Cancelling twice is harmless, and nothing that ran is undone.
pub(super) async fn cancel(State(state): State<Arc<ServeState>>, Path(run): Path<String>, headers: HeaderMap) -> Response {
    if !state.action_runs.lock().unwrap().contains_key(&run) {
        if let Some(found) = super::durable_runs::reachable(&state, &run, &headers, HttpMethod::Post) {
            return match found {
                Ok((runs, durable)) => super::durable_runs::cancel(&state, &runs, &durable),
                Err(refused) => refused,
            };
        }
    }
    let run = match authorized_run(&state, &run, &headers, HttpMethod::Post) {
        Ok(run) => run,
        Err(refused) => return refused,
    };
    let ended = run.result.lock().unwrap().is_some();
    if !ended {
        run.progress.request_cancel();
    }
    let status = if ended { StatusCode::OK } else { StatusCode::ACCEPTED };
    let mut response = (status, Json(run_status(&run))).into_response();
    private(response.headers_mut());
    response
}

/// `GET /runs/<run>/progress`: the run's snapshots as Server-Sent Events,
/// current first, final last.
pub(super) async fn progress(State(state): State<Arc<ServeState>>, Path(run): Path<String>, headers: HeaderMap) -> Response {
    if !state.action_runs.lock().unwrap().contains_key(&run) {
        if let Some(readable) = super::durable_runs::readable(&state, &run, &headers) {
            return match readable {
                Ok(_) => super::durable_runs::progress(state, run, headers),
                Err(refused) => refused,
            };
        }
    }
    let run = match authorized_run(&state, &run, &headers, HttpMethod::Get) {
        Ok(run) => run,
        Err(refused) => return refused,
    };
    struct Feed {
        state: Arc<ServeState>,
        run: Arc<ActionRun>,
        headers: HeaderMap,
        updates: tokio::sync::watch::Receiver<ProgressSnapshot>,
        sent: Option<u64>,
        done: bool,
    }
    // Subscribing takes the current snapshot with it, so nothing falls
    // between reading the state and following it.
    let updates = run.progress.subscribe();
    let feed = Feed { state, run, headers, updates, sent: None, done: false };
    let events = futures::stream::unfold(feed, |mut feed| async move {
        loop {
            if feed.done {
                return None;
            }
            // Access is checked before every delivery and once a second
            // while idle: a revoked session or role ends the stream.
            if authorized_run(&feed.state, &feed.run.id, &feed.headers, HttpMethod::Get).is_err() {
                return None;
            }
            let snapshot = feed.updates.borrow_and_update().clone();
            if feed.sent.map_or(true, |sent| snapshot.id > sent) {
                feed.sent = Some(snapshot.id);
                feed.done = snapshot.state.is_terminal();
                let event = Event::default().id(snapshot.id.to_string()).event("progress").json_data(&snapshot);
                return Some((event, feed));
            }
            tokio::select! {
                changed = feed.updates.changed() => {
                    if changed.is_err() {
                        feed.done = true;
                    }
                }
                _ = tokio::time::sleep(ACCESS_RECHECK) => {}
            }
        }
    });
    let mut response = Sse::new(events).into_response();
    private(response.headers_mut());
    response
}

/// The run `id`, when the caller may read it: the action's own policy holds
/// for them now, checked afresh through their session or their assistant
/// grant, and they are the person in the tenant who started it. Every other
/// case answers `404`, so a run's existence is not revealed to anyone else.
fn authorized_run(state: &Arc<ServeState>, id: &str, headers: &HeaderMap, method: HttpMethod) -> Result<Arc<ActionRun>, Response> {
    let not_found = || refusal(StatusCode::NOT_FOUND, "unknown_run", "no run with this ID is readable by this caller".to_string());
    let run = state.action_runs.lock().unwrap().get(id).cloned().ok_or_else(not_found)?;
    caller_is_starter(state, &run.action, &run.actor_id, &run.tenant_id, headers, method)?;
    Ok(run)
}

/// Whether the caller may read a run of `action` started by `actor_id` in
/// `tenant_id`: the action's policy holds for them now, through their
/// session or an assistant grant that covers the action, and they are that
/// person in that tenant. Anyone else gets `404`, so a run's existence is
/// never revealed. The one rule for transient and durable runs alike.
/// For a request of `method`: a session's POST, such as a cancel (cancel a
/// run CR-1), carries its CSRF token as every session POST does.
pub(super) fn caller_is_starter(
    state: &Arc<ServeState>,
    action: &ActionEndpoint,
    actor_id: &str,
    tenant_id: &str,
    headers: &HeaderMap,
    method: HttpMethod,
) -> Result<(), Response> {
    let not_found = || refusal(StatusCode::NOT_FOUND, "unknown_run", "no run with this ID is readable by this caller".to_string());
    let enforced = match super::enforce_grant(state, &action.policy, &action.path, headers) {
        Some(Ok((enforced, grant))) if grant.mode_for(&action.name).is_some() => enforced,
        Some(Ok(_)) => return Err(not_found()),
        Some(Err(refused)) => return Err(refused),
        None => super::enforce_route_policy(state, &action.policy, method, &action.path, headers)?,
    };
    if enforced.actor.id != actor_id || enforced.actor.tenant_id != tenant_id {
        return Err(not_found());
    }
    Ok(())
}

/// The final state of a run from its action's outcome: a declared error
/// result or a failure is `failed`, anything else `succeeded`. An action
/// that answered a stream ends with its stream instead
/// (`StreamEnded::run_state`, read in `actions::settled`). A run its
/// person cancelled ends `cancelled` instead ([`stopped_by_person`], CR-1);
/// a branch cancelled by a sibling's failure is counted in its group.
pub(super) fn ended_state<E>(outcome: &Result<Value, E>) -> RunState {
    match outcome {
        Ok(Value::ResultErr(_)) | Err(_) => RunState::Failed,
        Ok(_) => RunState::Succeeded,
    }
}

pub(super) fn private(headers: &mut HeaderMap) {
    headers.insert(header::CACHE_CONTROL, axum::http::HeaderValue::from_static("private, no-store"));
}

fn refusal(status: StatusCode, error: &str, detail: String) -> Response {
    let mut response = (status, Json(serde_json::json!({ "error": error, "detail": detail }))).into_response();
    private(response.headers_mut());
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contract names the routes the server answers at.
    #[test]
    fn the_contract_advertises_the_served_routes() {
        let served = corvid_abi::app_contract::ContractActionProgress::served();
        assert_eq!(served.prefer, "respond-async");
        assert_eq!(served.status.replace("{run}", ":run"), STATUS_ROUTE);
        assert_eq!(served.stream.replace("{run}", ":run"), PROGRESS_ROUTE);
        assert_eq!(served.cancel.replace("{run}", ":run"), CANCEL_ROUTE);
    }

    #[test]
    fn respond_async_is_read_among_other_preferences() {
        let mut headers = HeaderMap::new();
        headers.insert("prefer", "return=minimal, respond-async; wait=10".parse().unwrap());
        assert!(prefers_async(&headers));
        let mut other = HeaderMap::new();
        other.insert("prefer", "return=minimal".parse().unwrap());
        assert!(!prefers_async(&other));
        assert!(!prefers_async(&HeaderMap::new()));
    }
}
