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
//! records, checked afresh through their session. The answers themselves
//! are `corvid_runtime::activity_feed`'s, which a built server gives too.

use std::sync::Arc;

use axum::extract::{Path, RawQuery, State};
use axum::http::{header, HeaderMap, StatusCode};
use corvid_runtime::activity_feed::{self, FeedAnswer, ListQuery};
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_driver::RunError;
use corvid_runtime::activity::{ActivityRequest, Approval, Execution, RequestedBy, RunCost};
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
/// its ID: who asked, from the surface `trace` names, and what an assistant
/// said about it, in its own words. A store failure is logged and leaves the
/// call unrecorded, never refused: the history must not stop the work.
pub(super) fn begin(
    state: &ServeState,
    endpoint: &ActionEndpoint,
    enforced: &EnforcedRouteActor,
    inputs: &[Value],
    trace: &serde_json::Value,
) -> Option<String> {
    let request = ActivityRequest {
        tenant_id: enforced.actor.tenant_id.clone(),
        actor_id: enforced.actor.id.clone(),
        action: endpoint.name.clone(),
        requested_by: requested_by(trace),
        inputs: inputs_json(state, endpoint, inputs),
        requested_ms: super::epoch_ms(),
    };
    let id = logged(state.activity.record(&request))?;
    if let (RequestedBy::Assistant { .. }, Some(said)) = (&request.requested_by, trace["assistant_said"].as_str()) {
        logged(state.activity.set_assistant_said(&id, said));
    }
    Some(id)
}

/// What one run of entry `id` spent on models, from the run's own usage
/// ledger, added to the entry. Every run is charged, whatever it ended in:
/// a failed run's model calls were paid for too.
pub(super) fn charge(state: &ServeState, id: Option<&str>, spent: &corvid_runtime::LlmUsageLedger) {
    let Some(id) = id else { return };
    logged(state.activity.charge(id, &RunCost::of(&spent.totals())));
}

/// What the run of `agent` did, on the call's record: its result, its
/// declared error, a failure in public words, or, when an `approve` inside
/// it queued, the approval it waits for. A run that answered a stream is
/// recorded when the stream ends, by [`stream_ends`].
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

/// The record of a run that the person who started it cancelled (cancel a
/// run CR-1): `cancelled`, never `failed`, whether it stopped at its next
/// call or was taken out of the queue before it ran.
pub(super) fn stopped_by_person(state: &ServeState, id: Option<&str>) {
    let Some(id) = id else { return };
    logged(state.activity.set_execution(id, &Execution::stopped_by_person(super::epoch_ms())));
}

/// What ends the record of a call that answered a stream: the record stays
/// pending while the stream is sent, and is written once it ends, in the
/// words a built server writes it in ([`Execution::streamed`]). A run's
/// stream its person cancelled (`run`, asked to stop) that did not complete
/// first is recorded `cancelled` with its count (cancel a run CR-1), never
/// as the failure the stop surfaced as in the stream. What the run spent is
/// charged then too, since a stream's model calls are made as it is sent.
pub(super) fn stream_ends(
    state: &Arc<ServeState>,
    id: Option<String>,
    run: Option<Arc<corvid_runtime::run_progress::RunProgress>>,
    spent: corvid_runtime::LlmUsageLedger,
) -> Option<super::route_stream::OnStreamEnd> {
    let id = id?;
    let state = Arc::clone(state);
    Some(Box::new(move |ended, items_sent| {
        let at_ms = super::epoch_ms();
        let cancel_requested = run.as_deref().is_some_and(corvid_runtime::run_progress::RunProgress::cancel_requested);
        let execution = Execution::stream_ended(&ended, items_sent, cancel_requested, at_ms);
        // Only while the record is pending: a stream cut off by the server
        // stopping is dropped as one whose caller left, after the record
        // already says the server stopped.
        logged(state.activity.end_if_pending(&id, &execution));
        charge(&state, Some(&id), &spent);
    }))
}

/// The record `id` belongs to a durable run: the queue holds it, and runs
/// it again after a restart (`ActivityStore::hand_to_queue`).
pub(super) fn handed_to_queue(state: &ServeState, id: Option<&str>) {
    let Some(id) = id else { return };
    logged(state.activity.hand_to_queue(id));
}

/// A plain call's record, from when its run begins until it is answered.
/// A plain call belongs to its caller's connection: when the caller leaves
/// first, the server drops the call's work at its next step, and this, the
/// call's run being dropped with it, records the call as stopped because
/// its caller left (`Execution::caller_left`). A run started with `Prefer:
/// respond-async`, and a durable job's, are bound to no connection and
/// carry none.
pub(super) struct UntilAnswered {
    state: Arc<ServeState>,
    id: Option<String>,
    route: String,
}

impl UntilAnswered {
    /// Watch the plain call recorded as `id`, of `route`.
    pub(super) fn watch(state: &Arc<ServeState>, id: Option<&str>, route: &str) -> Self {
        Self { state: Arc::clone(state), id: id.map(str::to_string), route: route.to_string() }
    }

    /// The call was answered, or its answer is a stream that ends its own
    /// record: nothing more to record here.
    pub(super) fn answered(mut self) {
        self.id = None;
    }
}

impl Drop for UntilAnswered {
    fn drop(&mut self) {
        let Some(id) = self.id.take() else { return };
        // A run that panicked did not lose its caller.
        if std::thread::panicking() {
            return;
        }
        // Only while the record is pending: a server past its drain
        // deadline has already recorded that it stopped the call.
        if logged(self.state.activity.end_if_pending(&id, &Execution::caller_left(super::epoch_ms()))) == Some(true) {
            eprintln!("corvid serve: {}: stopped, because {}", self.route, corvid_runtime::activity::CALLER_LEFT_UNANSWERED);
        }
    }
}

/// A succeeded reversible run's change: the rows it wrote, kept for undo,
/// and its entry marked undoable. A run that failed, wrote nothing, or wrote
/// what undo cannot restore offers no undo.
pub(super) fn changed(state: &ServeState, id: &str, outcome: &Result<Value, RunError>, log: &corvid_runtime::change_log::ChangeLog) {
    let succeeded = matches!(outcome, Ok(value) if !super::reply::returned_an_error(value));
    if succeeded {
        logged(state.activity.offer_undo(id, log));
    }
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
    let action = match activity_feed::undo_requested(&state.activity, &tenant, &actor, &id) {
        Ok(action) => action,
        Err(answer) => return feed_response(answer),
    };
    let Some(endpoint) = state.action_catalog.iter().find(|endpoint| endpoint.name == action) else {
        return feed_response(activity_feed::not_undoable("the action no longer exists"));
    };
    // The person's authority, now: undoing is calling the action again.
    if endpoint.policy.requires_auth() {
        if let Err(refused) = super::enforce_route_policy(&state, &endpoint.policy, HttpMethod::Post, &endpoint.path, &headers) {
            return refused;
        }
    }
    let changes = match activity_feed::changes_to_undo(&state.activity, &id) {
        Ok(changes) => changes,
        Err(answer) => return feed_response(answer),
    };
    let outcome = corvid_vm::undo_changes(&state.ir, &state.runtime, &changes).await;
    feed_response(activity_feed::undo_answered(&state.activity, &tenant, &actor, &id, outcome, super::epoch_ms()))
}

/// A reviewer's decision on the approval `approval_id` ended as `decision`:
/// its call's approval part, and, when denied, its end.
pub(super) fn reviewed(state: &ServeState, approval_id: &str, reviewer: &str, decision: corvid_runtime::approval_activity::Reviewed) {
    logged(corvid_runtime::approval_activity::reviewed(&state.activity, approval_id, reviewer, decision, super::epoch_ms()));
}

/// The call an approval held now waits for its request's next step.
pub(super) fn waits_for_next_step(state: &ServeState, approval_id: &str, next_id: &str) {
    logged(corvid_runtime::approval_activity::waits_for_next_step(&state.activity, approval_id, next_id));
}

/// What the run an approval released spent on models, from that run's own
/// ledger, added to its call's entry.
pub(super) fn charge_after_approval(state: &ServeState, approval_id: &str, spent: &corvid_runtime::LlmUsageLedger) {
    logged(corvid_runtime::approval_activity::charge_run(&state.activity, approval_id, &RunCost::of(&spent.totals())));
}

/// The run an approval released: its execution, apart from the approval.
pub(super) fn ran_after_approval(state: &ServeState, approval_id: &str, ran: &corvid_runtime::approval_decisions::Ran) {
    logged(corvid_runtime::approval_activity::ran_after_approval(&state.activity, approval_id, ran, super::epoch_ms()));
}

fn execution_of(state: &ServeState, agent: &str, outcome: &Result<Value, RunError>) -> Execution {
    let at_ms = super::epoch_ms();
    match outcome {
        Ok(value) => {
            let reply = super::reply_encoding(state, agent);
            let encoded = reply.encode(value, &reply.ty).unwrap_or_else(|reason| serde_json::json!({ "public": reason }));
            // The one test of a returned error the reply's status is set
            // by, so a grounded `Err` is recorded as the error it is.
            Execution::answered(encoded, super::reply::returned_an_error(value), at_ms)
        }
        Err(error) => Execution::failed_to_answer(&super::public_failure::public_failure(error).detail, at_ms),
    }
}

/// `GET /__activity`: the signed-in person's own calls, newest first.
pub(super) async fn list(State(state): State<Arc<ServeState>>, RawQuery(query): RawQuery, headers: HeaderMap) -> Response {
    let enforced = match signed_in(&state, &headers, "/__activity") {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    let given = match crate::request_text::urlencoded_values(query.as_deref().unwrap_or("")) {
        Ok(given) => given,
        Err(problem) => return feed_response(FeedAnswer { status: 400, body: serde_json::json!({ "error": "invalid_query", "detail": problem }) }),
    };
    let query = match ListQuery::from_values(&given) {
        Ok(query) => query,
        Err(refused) => return feed_response(refused),
    };
    feed_response(activity_feed::list(&state.activity, &enforced.actor.tenant_id, &enforced.actor.id, &query))
}

/// `GET /__activity/<id>`: one of the person's own calls; anyone else's is
/// not found.
pub(super) async fn get(State(state): State<Arc<ServeState>>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let enforced = match signed_in(&state, &headers, "/__activity") {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    feed_response(activity_feed::get(&state.activity, &enforced.actor.tenant_id, &enforced.actor.id, &id))
}

fn signed_in(state: &ServeState, headers: &HeaderMap, path: &str) -> Result<EnforcedRouteActor, Response> {
    super::enforce_route_policy(state, &super::assistant_endpoint::signed_in(), HttpMethod::Get, path, headers)
}

/// A feed answer as this server's response.
fn feed_response(answer: FeedAnswer) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    private((status, Json(answer.body)).into_response())
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(header::CACHE_CONTROL, axum::http::HeaderValue::from_static(activity_feed::CACHE_CONTROL));
    response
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
