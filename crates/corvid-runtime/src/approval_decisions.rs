//! Approving, denying, listing and reading an approval, for every Corvid
//! server.
//!
//! What `POST /__approvals/<id>/approve` and `/deny`, `GET /__approvals` and
//! `GET /__approvals/<id>` answer is decided here,
//! once (`docs/proposals/native-callers.md`, "Deciding, in the runtime"). A
//! server gives what only it can do through [`DecisionServer`]: begin a
//! decision under its own note, read the request it holds, check that the
//! person who asked may still ask, run the held request, shape and keep
//! the answer, record its activity and log. `corvid serve` runs the held
//! request in the interpreter; a built server's runner calls the handler
//! it was compiled with.
//!
//! Deciding starts from a reviewer already verified for this approval
//! (`approval_reviewer::reviewer_of`) and its still-pending record; listing
//! and reading start from a caller the server has verified as a reviewer,
//! or as the person who made the request.

use std::ops::DerefMut;
use std::sync::Arc;

use crate::approval_activity::Reviewed;
use crate::approval_authorization::ApprovalActorContext;
use crate::approval_decision::{BegunDecision, CannotBegin};
use crate::approval_queue::WhetherItRan;
use crate::approval_queue::{ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::approval_reviewer::ReviewerRefusal;
use crate::approved_results::{ApprovedResults, Kept};
use crate::granted_approval::{DecidedBy, GrantedApprover, NotGranted};
use crate::AuthActor;

/// What a server answers: a status and its JSON body.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub status: u16,
    pub body: serde_json::Value,
}

impl Answer {
    fn new(status: u16, body: serde_json::Value) -> Self {
        Self { status, body }
    }

    /// A refusal the reviewer check or the decision's beginning gives.
    pub fn refused(refusal: ReviewerRefusal) -> Self {
        Self { status: refusal.status(), body: refusal.public_json() }
    }
}

/// Why a held request could not be read back.
#[derive(Debug)]
pub enum CannotRestore {
    /// The program changed since the request was held: the handler is
    /// gone, or its parameters no longer read the stored arguments.
    Changed(String),
    /// The store failed.
    Store(String),
}

/// How a held request's run ended.
#[derive(Debug, Clone)]
pub enum Ran {
    /// It answered: its result encoded as the handler's return type, or
    /// why it could not be, whether the result is an error the handler
    /// returned, and the refusal a page was returned with
    /// (`return status 422 <page>`), which the decision's answer carries
    /// as `result_status`.
    Answered { encoded: Result<serde_json::Value, String>, returned_error: bool, page_status: Option<u16> },
    /// It failed: the public sentence for it. The server has logged the
    /// failure itself, with what only its log may hold.
    Failed { detail: String },
}

/// What only a server can do while an approval is decided.
#[allow(async_fn_in_trait)]
pub trait DecisionServer {
    /// A request this server holds for its approval.
    type Held;
    /// A decision this server began, with whatever note of its own it keeps.
    type Decision: DerefMut<Target = BegunDecision>;

    fn queue(&self) -> &ApprovalQueueRuntime;
    /// Where what an approved request answered is kept for its readers.
    fn results(&self) -> &ApprovedResults;
    /// Begin a decision on approval `id`.
    fn begin(&self, id: &str, tenant_id: &str) -> Result<Self::Decision, CannotBegin>;
    /// The request held for approval `id`, read back against the program
    /// as it is now. `None`: nothing is held for it.
    fn held(&self, id: &str) -> Option<Result<Self::Held, CannotRestore>>;
    /// The handler a held request calls.
    fn handler_of<'a>(&self, held: &'a Self::Held) -> &'a str;
    /// Drop the request held for `id`; it will never run.
    fn drop_held(&self, id: &str);
    /// Hold the request held for `id` for `next_id` too: the request
    /// reached its next `approve`, which waits as approval `next_id`.
    fn hold_for_next(&self, id: &str, next_id: &str) -> Result<(), String>;
    /// Note why the held request for `id` did not run, for a reviewer who
    /// reads the approval.
    fn held_failed(&self, id: &str, detail: &str);
    /// Why the held request for `id` last did not run, if it did not.
    fn last_held_error(&self, id: &str) -> Option<String>;
    /// Whether the person who made `record`'s request may still make it,
    /// read fresh: a reviewer's yes never lends authority they have lost.
    fn may_still_ask(&self, handler: &str, record: &ApprovalQueueRecord) -> bool;
    /// Run a held request under `approver`, which says yes to the calls
    /// reviewers were shown, each once, in order, and stops the run at a
    /// next step.
    async fn run(&self, held: Self::Held, approver: Arc<GrantedApprover>) -> Ran;
    /// The answer to a decided run, `status` (`approved` or `not_needed`)
    /// with its `detail` and `result`, shaped as this server answers a
    /// handler's result. It is then kept for its readers ([`keep_result`]).
    fn decided_answer(&self, handler: &str, status: &str, detail: Option<String>, result: serde_json::Value) -> serde_json::Value;
    /// Record how `reviewer`'s decision on approval `id` ended, through
    /// `crate::approval_activity::reviewed`.
    fn reviewed(&self, id: &str, reviewer: &str, decision: Reviewed);
    /// Record that the call approval `id` held now waits for its next
    /// step, approval `next_id`.
    fn waits_for_next_step(&self, id: &str, next_id: &str);
    /// Record the run an approval released.
    fn ran_after_approval(&self, id: &str, handler: &str, ran: &Ran);
    /// Charge the call approval `id` held what the run [`Self::run`] just
    /// made spent on models, through
    /// `crate::approval_activity::charge_run`. Called once after every
    /// released run, however it ended: answered, failed, stopped at its
    /// next step or refused as changed. Every server implements it, so
    /// none can leave a run's spend off the entry.
    fn charge_run(&self, id: &str);
    /// Log a failure whose cause stays out of the answer.
    fn log_internal(&self, route: &str, code: &str, cause: &str);
    /// What the entry point `handler` declares for its steps, as the
    /// program reads now. A server that cannot enforce `reviewers:
    /// different` refuses to build or start such a program, so this
    /// default, today's rule, is never a weaker one silently.
    fn step_policy(&self, handler: &str) -> StepPolicy {
        let _ = handler;
        StepPolicy::default()
    }
}

/// An entry point's declared rules for the steps of one request
/// (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepPolicy {
    /// The role a step takes when its `approve` names none with `by`: the
    /// `@approval` role. `None` keeps the role of the step before it.
    pub role: Option<String>,
    /// `reviewers:`, when the entry point declares it. Not declared, or
    /// `may_repeat`, lets one reviewer approve every step.
    pub reviewers: Option<corvid_ast::ReviewerRule>,
}

/// The answer to a decided run: its `status` (`approved` or `not_needed`),
/// the handler's `result`, a `detail` when there is one, and, when the
/// handler answers a page, `result_kind: "page"`, so a reader shows it as
/// one. Every server shapes [`DecisionServer::decided_answer`] with this.
pub fn decided(status: &str, detail: Option<String>, result: serde_json::Value, page: bool) -> serde_json::Value {
    let mut answer = serde_json::json!({ "status": status, "result": result });
    if let Some(detail) = detail {
        answer["detail"] = serde_json::json!(detail);
    }
    if page {
        answer["result_kind"] = serde_json::json!("page");
    }
    answer
}

/// A decided run's answer, with the refusal its page was returned with
/// (`return status 422 <page>`) as `result_status`, so the reviewer and
/// the person who asked read that the request ran and was refused. The
/// decision itself still went through: the request ran.
fn with_refusal(mut answer: serde_json::Value, page_status: Option<u16>) -> serde_json::Value {
    if let Some(status) = page_status {
        answer["result_status"] = serde_json::json!(status);
    }
    answer
}

/// What is asked, written for a person: `CloseAsRefunded(7, "charged
/// twice")`, a record as its fields by label, a secret as `hidden`.
pub use crate::approval_call::call_text;

/// The answer when the approval store fails: `code` and a fixed sentence,
/// with `extra` fields beside them. The store's own error, which can name
/// files and internals, goes to the server's log.
pub fn store_failure(server: &impl DecisionServer, route: &str, code: &'static str, error: &dyn std::fmt::Display, extra: serde_json::Value) -> Answer {
    server.log_internal(route, code, &error.to_string());
    let mut body = serde_json::json!({ "error": code, "detail": crate::approval_reviewer::APPROVAL_STORE_FAILED });
    if let (Some(body), serde_json::Value::Object(extra)) = (body.as_object_mut(), extra) {
        body.extend(extra);
    }
    Answer::new(500, body)
}

/// Approve approval `id` for `reviewer`: run its held request under the
/// one-call approver, and record the approval only after the run succeeds.
pub async fn approve(server: &impl DecisionServer, id: &str, reviewer: &AuthActor, record: &ApprovalQueueRecord) -> Answer {
    // The queue's own authorization runs BEFORE the held request does: the
    // request's side effect cannot be undone, so an approval past its
    // expiry, or one delegated to someone else, must never run it. The
    // transition below checks the same rule again, but only after the run.
    if let Some(refused) = refuse_before_running(server, id, reviewer, record) {
        return refused;
    }

    // One decision at a time, for every server sharing the approval's
    // store: the held request runs for one approval only, and a denial
    // cannot land while it runs. Returning without recording gives the
    // decision back, and the approval is pending again.
    let mut decision = match server.begin(id, &record.tenant_id) {
        Ok(decision) => decision,
        Err(cannot) => return Answer::refused(cannot.refusal(id)),
    };

    // The held request is read before the queue moves. If the handler
    // fails, the approval stays pending and the request stays held, so the
    // reviewer can approve again without the request being sent again;
    // it is dropped only once the decision is recorded. It is held beside
    // the approval queue, so it is here after a restart when a data
    // directory is set, and read back against the program as it is now.
    let held = match server.held(id) {
        Some(Ok(held)) => held,
        Some(Err(CannotRestore::Changed(why))) => {
            return Answer::new(
                409,
                serde_json::json!({
                    "error": "held_request_changed",
                    "id": id,
                    "detail": format!("the program changed since this request was held, so it does not run: {why}. Deny it, and send the request again."),
                }),
            );
        }
        Some(Err(CannotRestore::Store(why))) => {
            server.log_internal(&format!("POST /__approvals/{id}/approve"), "held_request_unreadable", &format!("could not read the request held for approval `{id}`: {why}"));
            return Answer::new(500, serde_json::json!({ "error": "held_request_unreadable", "id": id }));
        }
        None => {
            return Answer::new(
                409,
                serde_json::json!({
                    "error": "no_pending_invocation",
                    "id": id,
                    "detail": "approval is pending but no request is held for it, so there is nothing to run. Without CORVID_SERVE_DATA_DIR a held request lives only in the process that queued it; deny the approval and send the request again.",
                }),
            );
        }
    };
    let handler = server.handler_of(&held).to_string();

    // The person who asked must still be allowed to ask: approval can come
    // much later, after a restart, and a reviewer's yes never lends the
    // requester authority they have lost.
    if !server.may_still_ask(&handler, record) {
        return Answer::new(
            403,
            serde_json::json!({
                "error": "requester_lost_access",
                "id": id,
                "detail": "the person who made this request can no longer call it, so it does not run; deny the approval",
            }),
        );
    }

    // Re-run the held request under an approver that answers yes to the
    // one call the reviewer was shown, once, and to nothing else. Data
    // can have changed since the request was held, so the re-run can
    // reach its `approve` with other arguments, or reach another
    // `approve`; neither is answered yes.
    let shown = match server.queue().arguments(&record.tenant_id, id) {
        Ok(arguments) => arguments,
        Err(e) => {
            server.log_internal(&format!("POST /__approvals/{id}/approve"), "approval_arguments_unreadable", &format!("could not read what approval `{id}` was shown as: {e}"));
            return Answer::new(500, serde_json::json!({ "error": "approval_arguments_unreadable", "id": id }));
        }
    };
    // A request that reached more than one `approve` is approved one step
    // at a time. The steps before this one are granted as the queue
    // recorded them, each once, in order; this one last.
    let route = format!("POST /__approvals/{id}/approve");
    let (mut calls, mut roles, first_id) = match steps_before(server, id, record) {
        Ok(steps) => steps,
        Err(StepsBefore::NotApproved { action, status }) => {
            return Answer::new(
                409,
                serde_json::json!({
                    "error": "earlier_step_not_approved",
                    "id": id,
                    "detail": format!("an earlier step of this request, `{action}`, is {status}, not approved, so it does not run. Deny this approval."),
                }),
            );
        }
        Err(StepsBefore::Store(e)) => return store_failure(server, &route, "approval_steps_unreadable", &e, serde_json::json!({})),
    };
    // `reviewers: different`: nobody approves two steps of one request.
    // A denial is open to every reviewer; it runs nothing.
    let policy = server.step_policy(&handler);
    if policy.reviewers == Some(corvid_ast::ReviewerRule::Different) {
        match approved_earlier_step(server, id, &reviewer.id) {
            Ok(Some(action)) => {
                return Answer::new(
                    403,
                    serde_json::json!({
                        "error": "reviewer_decided_earlier_step",
                        "id": id,
                        "detail": format!("You approved an earlier step of this request ({action}). It needs a different person."),
                    }),
                );
            }
            Ok(None) => {}
            Err(e) => return store_failure(server, &route, "approval_steps_unreadable", &e, serde_json::json!({})),
        }
    }
    let next_id = format!("{first_id}-step-{}", calls.len() + 2);
    calls.push((record.action.clone(), shown.clone()));
    roles.push(record.required_role.clone());
    let decided_by = DecidedBy { steps: roles, entry_point: policy.role.clone() };
    let granted = Arc::new(GrantedApprover::steps(calls, next_id).decided_by(decided_by));
    let ran = server.run(held, granted.clone()).await;
    // What the run spent is charged to the call's entry now, once, before
    // anything below moves the entry to a next step: every way the run
    // ended paid for the model calls it made.
    server.charge_run(id);

    // Before its last approved step the run reached a call the request's
    // record does not hold (`crate::held_record`): what it did when it was
    // asked would now be done differently, or again. The call was not
    // made; the approval stays pending for a reviewer to deny.
    if let Some(call) = granted.work_changed() {
        let detail = format!(
            "before `{}`, this request now calls {call} differently from when it was asked, so it would do it a second time. Nothing ran. Deny it, and ask again.",
            record.action
        );
        server.held_failed(id, &detail);
        return Answer::new(409, serde_json::json!({ "error": "work_before_approval_changed", "id": id, "detail": detail, "approval_status": "pending" }));
    }

    // The request asked for something the reviewer was not shown, or did
    // not reach what they approved. It is not recorded as approved, and
    // stays pending for a reviewer to deny; the person sends it again.
    if let Some(changed) = no_longer_as_shown(&granted) {
        server.held_failed(id, &changed);
        return Answer::new(409, serde_json::json!({ "error": "approval_changed", "id": id, "detail": changed, "approval_status": "pending" }));
    }

    // The request reached its next `approve`, after every step approved so
    // far, and stopped there. That step is queued for a reviewer and the
    // request held for it; then this step is recorded as approved.
    if let Some((label, arguments)) = granted.next_step() {
        // The next step is for the role its `approve` names with `by`, or
        // else its entry point's.
        let next_role = granted.next_step_role().or(policy.role.clone());
        return approve_and_wait(server, &route, decision, reviewer, record, granted.next_id(), &label, &arguments, next_role.as_deref(), &shown);
    }

    match ran {
        // The request ran to its end without reaching the approved call:
        // what it does no longer needs approval. Its work is done, so it
        // must not stay held to be run again. Nothing was approved, and
        // the record says so: the approval is closed as not needed, the
        // status everyone who reads it is then given.
        Ran::Answered { encoded, returned_error, page_status } if !granted.used() => {
            let result = answered_result(&encoded);
            let actor = reviewer_context(reviewer, record);
            if let Err(e) = decision.close_as_not_needed(&actor) {
                return store_failure(server, &route, "approval_transition_failed", &e, serde_json::json!({ "handler_outcome": "succeeded" }));
            }
            server.drop_held(id);
            server.reviewed(id, &reviewer.id, Reviewed::NotNeeded);
            server.ran_after_approval(id, &handler, &Ran::Answered { encoded, returned_error, page_status });
            let detail = format!("the request ran without asking for `{}`, so nothing was approved", call_text(&record.action, &shown));
            let answer = with_refusal(server.decided_answer(&handler, crate::approval_queue::NOT_NEEDED, Some(detail), result), page_status);
            Answer::new(200, keep_result(server, record, &handler, answer))
        }
        Ran::Answered { encoded, returned_error, page_status } => {
            let result = answered_result(&encoded);
            // The handler succeeded: now the decision is recorded under the
            // verified reviewer, and the held request dropped. The queue's
            // own tenant and self-approval checks run again as defense in
            // depth.
            let actor = reviewer_context(reviewer, record);
            if let Err(e) = decision.approve_after_running(&actor, "approved via /__approvals/:id/approve") {
                // The request ran and its decision could not be written.
                // The decision is not given back: the approval stays
                // begun, reads as interrupted, and only a denial closes
                // it, so the request cannot run a second time.
                return store_failure(server, &route, "approval_transition_failed", &e, serde_json::json!({ "handler_outcome": "succeeded" }));
            }
            server.drop_held(id);
            server.reviewed(id, &reviewer.id, Reviewed::Approved);
            server.ran_after_approval(id, &handler, &Ran::Answered { encoded, returned_error, page_status });
            let answer = with_refusal(server.decided_answer(&handler, "approved", None, result), page_status);
            Answer::new(200, keep_result(server, record, &handler, answer))
        }
        // The handler failed: the approval stays pending and the request
        // held, with its public sentence kept for a reviewer reading why.
        // The reviewer can approve again to retry, or deny to end it;
        // retrying runs the same one-call grant, so nothing here passes
        // the original `approve` boundary.
        Ran::Failed { detail } => {
            server.held_failed(id, &detail);
            Answer::new(
                500,
                serde_json::json!({
                    "error": "approved_execution_failed",
                    "detail": detail,
                    "approval_status": "pending",
                    "retry": {
                        "possible": true,
                        "url": format!("/__approvals/{id}/approve"),
                        "note": "approval was not consumed; POST again to retry, or POST /__approvals/<id>/deny to terminate the pending invocation if the handler is permanently broken",
                    },
                }),
            )
        }
    }
}

/// Deny approval `id` for `reviewer`. Its held request never runs. A
/// decision a server began and never recorded, because it stopped, is
/// closed by this denial: the audit record names it and says its request
/// may have run.
pub fn deny(server: &impl DecisionServer, id: &str, reviewer: &AuthActor, record: &ApprovalQueueRecord) -> Answer {
    let actor = reviewer_context(reviewer, record);
    let denied = match server.begin(id, &record.tenant_id) {
        Ok(mut decision) => decision.deny(&actor, "denied via /__approvals/:id/deny"),
        Err(CannotBegin::Interrupted { begun_by, .. }) => server
            .queue()
            .close_interrupted_decision(id, &record.tenant_id, &actor, &begun_by, crate::tracing::now_ms())
            .map(|_| ()),
        Err(cannot) => return Answer::refused(cannot.refusal(id)),
    };
    if let Err(e) = denied {
        return store_failure(server, &format!("POST /__approvals/{id}/deny"), "approval_transition_failed", &e, serde_json::json!({}));
    }
    server.drop_held(id);
    server.reviewed(id, &reviewer.id, Reviewed::Denied);
    Answer::new(200, serde_json::json!({ "status": "denied", "id": id }))
}

/// Who is reading an approval's result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reader {
    /// Holds the permission to decide.
    Reviewer,
    /// Made the request.
    Requester,
}

/// The wall clock, which kept results are timed by.
fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Keep what an approved request answered, and hand the answer back for
/// the reviewer. It is kept as long after the decision as the request was
/// allowed to wait for one: the time the approval's own policy declares.
/// A store that fails is logged and does not fail the approval, which has
/// already run.
pub fn keep_result(server: &impl DecisionServer, record: &ApprovalQueueRecord, handler: &str, answer: serde_json::Value) -> serde_json::Value {
    let mut keep = serde_json::Map::new();
    for field in ["result", "result_kind", "result_status"] {
        if let Some(value) = answer.get(field) {
            keep.insert(field.to_string(), value.clone());
        }
    }
    let waited_for = record.expires_ms.saturating_sub(record.created_ms);
    let until = wall_ms().saturating_add(waited_for);
    if let Err(error) = server.results().keep(&record.id, handler, &serde_json::Value::Object(keep), until) {
        server.log_internal(
            &format!("POST /__approvals/{}/approve", record.id),
            "approved_result_not_kept",
            &format!("the result of approval `{}` was not kept for its requester: {error}", record.id),
        );
    }
    answer
}

/// Add what `record`'s request returned to `view`, for `reader`.
///
/// The requester is shown the result only while they may still make the
/// request: the entry point's own rule is checked again, against their
/// roles as they are now. Being let ask is not being let read the answer
/// for ever. A result that is gone, or was too large to keep, is named.
pub fn add_result(server: &impl DecisionServer, view: &mut serde_json::Value, record: &ApprovalQueueRecord, reader: Reader) {
    match server.results().read(&record.id, wall_ms()) {
        None => {}
        Some(Kept::TooLarge) => view["result_too_large"] = serde_json::json!(true),
        Some(Kept::Gone { kept_until_ms }) => view["result_kept_until_ms"] = serde_json::json!(kept_until_ms),
        Some(Kept::Answer { agent, answer }) => {
            if reader == Reader::Requester && !server.may_still_ask(&agent, record) {
                return;
            }
            if let serde_json::Value::Object(fields) = answer {
                for (name, value) in fields {
                    view[name] = value;
                }
            }
        }
    }
}

/// The pending approvals of `tenant`, each with the arguments a reviewer
/// is shown. Arguments that cannot be read fail the listing: a reviewer is
/// never shown a request with them silently left out.
pub fn waiting(queue: &ApprovalQueueRuntime, tenant: &str) -> Result<Vec<(ApprovalQueueRecord, Vec<serde_json::Value>)>, crate::RuntimeError> {
    queue.list_by_tenant(tenant).and_then(|records| {
        records
            .into_iter()
            .filter(|r| r.status == "pending")
            .map(|r| {
                let arguments = queue.arguments(&r.tenant_id, &r.id)?;
                Ok((r, arguments))
            })
            .collect()
    })
}

/// `GET /__approvals` for a program: the pending approvals of the verified
/// reviewer's tenant, with what each asks and how many times it was asked
/// again while it waited. No process-wide tenant, no scan across tenants.
pub fn list(server: &impl DecisionServer, tenant: &str) -> Answer {
    match waiting(server.queue(), tenant) {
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
                        "asked_again": server.queue().asked_again(&r.id).unwrap_or(0),
                    })
                })
                .collect();
            Answer::new(200, serde_json::json!({ "approvals": entries }))
        }
        Err(e) => store_failure(server, "GET /__approvals", "approval_queue_list_failed", &e, serde_json::json!({})),
    }
}

/// `GET /__approvals/<id>` for a reviewer of `tenant`: the whole record,
/// whether its request ran, why it last did not run if it failed, and what
/// an approved run returned. An approval of another tenant reads as
/// missing.
pub fn reviewer_view(server: &impl DecisionServer, id: &str, tenant: &str) -> Answer {
    let queue = server.queue();
    let found = queue.get(id).and_then(|record| match record {
        Some(record) if record.tenant_id == tenant => {
            let arguments = queue.arguments(&record.tenant_id, &record.id)?;
            let ran = queue.whether_it_ran(&record)?;
            Ok(Some((record, arguments, ran)))
        }
        _ => Ok(None),
    });
    match found {
        Ok(Some((record, arguments, ran))) => {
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
            say_not_needed(&mut body, &record.status);
            // A reviewer asking why an approval is still pending after they
            // approved it reads the failure, and that they may retry or deny.
            if let Some(err) = server.last_held_error(id) {
                body["last_handler_error"] = serde_json::json!(err);
                body["retry_possible"] = serde_json::json!(true);
            }
            // A step of a request with several `approve` statements names
            // the step before it and the one after.
            for (field, other) in [("follows", queue.follows(id)), ("next_approval", queue.followed_by(id))] {
                match other.and_then(|other| other.map(|other| queue.get(&other)).transpose()) {
                    Ok(Some(Some(step))) => body[field] = serde_json::json!({ "id": step.id, "action": step.action, "status": step.status }),
                    Ok(_) => {}
                    Err(e) => return store_failure(server, &format!("GET /__approvals/{id}"), "approval_queue_get_failed", &e, serde_json::json!({})),
                }
            }
            // A reviewer was sent the result when they approved; it is
            // here when they come back to the request.
            add_result(server, &mut body, &record, Reader::Reviewer);
            Answer::new(200, body)
        }
        Ok(None) => Answer::new(404, serde_json::json!({ "error": "approval_not_found", "id": id })),
        Err(e) => store_failure(server, &format!("GET /__approvals/{id}"), "approval_queue_get_failed", &e, serde_json::json!({})),
    }
}

/// `GET /__approvals/<id>` for `caller`, signed in: a reviewer, who holds
/// the permission to decide, reads the whole record ([`reviewer_view`]);
/// the person who made the request reads the state of their own
/// ([`requester_view`]); anyone else is refused exactly as for an id that
/// does not exist, so an id is never confirmed to someone it does not
/// belong to. Who the requester is comes from the approval's record,
/// written from the verified session when the request was made; nothing
/// the caller sends decides it. The decision is audited under the
/// requirement actually applied.
pub fn read(server: &impl DecisionServer, auth: &crate::SessionAuthRuntime, caller: &AuthActor, permissions: &[String], id: &str, trace: &str) -> (Option<Reader>, Answer) {
    let route = format!("/__approvals/{id}");
    if permissions.iter().any(|held| held == crate::approval_reviewer::APPROVALS_DECIDE_PERMISSION) {
        return (Some(Reader::Reviewer), reviewer_view(server, id, &caller.tenant_id));
    }
    let own = match server.queue().get(id) {
        Ok(Some(record)) if record.tenant_id == caller.tenant_id && record.requester_actor_id == caller.id => Some(record),
        Ok(_) => None,
        Err(error) => return (None, read_failed(&error)),
    };
    let summary = format!("permission:{} or the requester", crate::approval_reviewer::APPROVALS_DECIDE_PERMISSION);
    auth.record_authorization_decision_or_say_why(&route, Some(&caller.id), Some(&caller.tenant_id), &summary, own.is_some(), trace);
    let Some(record) = own else {
        let refusal = crate::route_policy::PolicyRefusal::INSUFFICIENT_AUTHORITY;
        return (None, Answer::new(refusal.status, refusal.public_json()));
    };
    let steps = match server.queue().steps_of(&record.id) {
        Ok(steps) => steps,
        Err(error) => return (None, read_failed(&error)),
    };
    match server.queue().whether_it_ran(&record) {
        Ok(ran) => (Some(Reader::Requester), Answer::new(200, requester_view(server, &record, &steps, ran))),
        Err(error) => (None, read_failed(&error)),
    }
}

/// The answer when the store fails while one approval is read: its code
/// and the store's own words, as `corvid serve` has always answered it.
/// Every other approval answer gives a fixed sentence and logs the cause;
/// this one is filed to do the same.
fn read_failed(error: &dyn std::fmt::Display) -> Answer {
    Answer::new(500, serde_json::json!({ "error": "approval_queue_get_failed", "detail": error.to_string() }))
}

/// What the person who made `record`'s request reads of it: which request,
/// what it asked to do, and where it stands (`not_needed` for a request
/// that ran without reaching its `approve`, with a `detail` that says so),
/// with whether it ran (`yes`, `no` or `unknown`: a request closed as
/// denied may have run), and what an approved run returned while they may
/// still ask. Not the arguments, which the program computed and may hold
/// what the requester never sent; not the reviewer's retry details; not
/// the tenant or the requester's own id.
///
/// A request that reached several `approve` statements is approved one
/// step at a time, and `steps` holds them all, first to last. The person
/// reads where the request stands, whichever step's address they hold:
/// what the last step asks, its status and its result, with `steps`
/// listing each step's action and status. A request of one step reads
/// as it always has, with no `steps`.
pub fn requester_view(server: &impl DecisionServer, record: &ApprovalQueueRecord, steps: &[ApprovalQueueRecord], ran: WhetherItRan) -> serde_json::Value {
    let now = steps.last().filter(|_| steps.len() > 1).unwrap_or(record);
    let mut view = serde_json::json!({
        "id": record.id,
        "action": now.action,
        "status": now.status,
        "ran": ran.as_str(),
        "created_ms": record.created_ms,
        "updated_ms": now.updated_ms,
    });
    say_not_needed(&mut view, &now.status);
    if steps.len() > 1 {
        view["steps"] = steps.iter().map(|step| serde_json::json!({ "id": step.id, "action": step.action, "status": step.status })).collect();
    }
    add_result(server, &mut view, now, Reader::Requester);
    view
}

/// Say in words, in `view`'s `detail`, that an approval whose `status` is
/// not needed ran without needing approval. A reader of the JSON is told
/// what the status means where they read it.
fn say_not_needed(view: &mut serde_json::Value, status: &str) {
    if status == crate::approval_queue::NOT_NEEDED {
        view["detail"] = serde_json::json!(crate::approval_queue::NOT_NEEDED_DETAIL);
    }
}

/// A run's result as a decided answer holds it: what could not be encoded
/// is named, not sent.
fn answered_result(encoded: &Result<serde_json::Value, String>) -> serde_json::Value {
    encoded.clone().unwrap_or_else(|reason| serde_json::json!({ "error": "unencodable_response", "detail": reason }))
}

/// Why a re-run asked for something no reviewer approved, in words for
/// them, naming the step it had reached; `None` when it asked for nothing
/// else.
fn no_longer_as_shown(granted: &GrantedApprover) -> Option<String> {
    let next = "Deny this approval and ask the person to send the request again";
    granted.not_granted().map(|not_granted| match not_granted {
        NotGranted::Other { label, arguments, expected: (action, shown) } => format!(
            "the request did not run as shown: it was approved as `{}` and now asks for `{}`, which nobody was shown. {next}.",
            call_text(&action, &shown),
            call_text(&label, &arguments)
        ),
        NotGranted::OtherRole { step: (action, shown), asks, decided } => format!(
            "`{}` now needs the approval of `{asks}`, and it was put before `{decided}`, so nothing ran. {next}.",
            call_text(&action, &shown)
        ),
    })
}

/// Why the steps before an approval could not be granted.
enum StepsBefore {
    /// An earlier step is not approved: its action and status.
    NotApproved { action: String, status: String },
    Store(crate::RuntimeError),
}

/// The steps of `record`'s request before it, each as the queue recorded
/// what was approved, first to last, with the role that decided each, and
/// the id of the first step, which names the later ones. Every one must be
/// approved.
/// The action of an earlier step of `id`'s request that `reviewer`
/// approved, if they approved one.
fn approved_earlier_step(server: &impl DecisionServer, id: &str, reviewer: &str) -> Result<Option<String>, crate::RuntimeError> {
    let steps = server.queue().steps_of(id)?;
    Ok(steps
        .iter()
        .take_while(|step| step.id != id)
        .find(|step| step.status == "approved" && step.approver_actor_id.as_deref() == Some(reviewer))
        .map(|step| step.action.clone()))
}

fn steps_before(server: &impl DecisionServer, id: &str, record: &ApprovalQueueRecord) -> Result<(Vec<crate::granted_approval::Call>, Vec<String>, String), StepsBefore> {
    let queue = server.queue();
    let steps = queue.steps_of(id).map_err(StepsBefore::Store)?;
    let (mut calls, mut roles) = (Vec::new(), Vec::new());
    for step in steps.iter().take_while(|step| step.id != id) {
        if step.status != "approved" {
            return Err(StepsBefore::NotApproved { action: step.action.clone(), status: step.status.clone() });
        }
        calls.push((step.action.clone(), queue.arguments(&record.tenant_id, &step.id).map_err(StepsBefore::Store)?));
        roles.push(step.required_role.clone());
    }
    let first = steps.first().map_or_else(|| id.to_string(), |step| step.id.clone());
    Ok((calls, roles, first))
}

/// The run stopped at the request's next `approve`, `label(arguments)`,
/// after every step approved so far: queue it as `next_id`, hold the
/// request for it, and record this step as approved by `reviewer`. The
/// reviewer is answered `202` with what the request now waits for.
#[allow(clippy::too_many_arguments)]
fn approve_and_wait(
    server: &impl DecisionServer,
    route: &str,
    mut decision: impl DerefMut<Target = BegunDecision>,
    reviewer: &AuthActor,
    record: &ApprovalQueueRecord,
    next_id: &str,
    label: &str,
    arguments: &[serde_json::Value],
    next_role: Option<&str>,
    shown: &[serde_json::Value],
) -> Answer {
    let id = record.id.as_str();
    // The request is held for the next step, and the step queued, before
    // this step is recorded: a failure in between leaves this step pending
    // to be approved again, never a request approved with nothing holding
    // it. A step that waits always has its request held.
    if let Err(e) = server.hold_for_next(id, next_id) {
        return store_failure(server, route, "held_request_not_carried", &e, serde_json::json!({ "approval_status": "pending" }));
    }
    if let Err(e) = server.queue().queue_next_step_as(record, next_id, label, arguments, next_role) {
        server.drop_held(next_id);
        return store_failure(server, route, "approval_next_step_not_queued", &e, serde_json::json!({ "approval_status": "pending" }));
    }
    let next = call_text(label, arguments);
    let actor = reviewer_context(reviewer, record);
    if let Err(e) = decision.approve_after_running(&actor, &format!("approved via /__approvals/:id/approve; the request now waits for `{next}`")) {
        return store_failure(server, route, "approval_transition_failed", &e, serde_json::json!({ "handler_outcome": "waits for its next step" }));
    }
    server.drop_held(id);
    server.reviewed(id, &reviewer.id, Reviewed::Approved);
    server.waits_for_next_step(id, next_id);
    Answer::new(
        202,
        serde_json::json!({
            "status": "approved",
            "id": id,
            "detail": format!("Approved `{}`. The request now asks for `{next}`, which waits for a reviewer.", call_text(&record.action, shown)),
            "next_approval": {
                "id": next_id,
                "action": label,
                "arguments": arguments,
                "poll": crate::approval_answers::poll_address(next_id),
            },
        }),
    )
}

/// Refuse an approval the queue would refuse to record, before its held
/// request runs: `410 approval_expired` (and the approval is marked
/// expired) past its expiry, `403 approval_refused` for any other rule the
/// queue holds, such as a delegation to someone else.
fn refuse_before_running(server: &impl DecisionServer, id: &str, reviewer: &AuthActor, record: &ApprovalQueueRecord) -> Option<Answer> {
    let now = crate::tracing::now_ms();
    let actor = reviewer_context(reviewer, record);
    if now >= record.expires_ms {
        let _ = server.queue().expire(id, &record.tenant_id, &actor.actor_id, Some("expired before approval"), now);
        // An expired approval never runs, so its held request is dropped.
        server.drop_held(id);
        return Some(Answer::new(
            410,
            serde_json::json!({
                "error": "approval_expired",
                "id": id,
                "detail": "the approval expired before it was approved, so its request did not run; send the request again for a new approval",
            }),
        ));
    }
    let refused = crate::authorize_approval_transition(record, &actor, crate::ApprovalTransitionKind::Approve, now).err()?;
    Some(Answer::new(403, serde_json::json!({ "error": "approval_refused", "id": id, "detail": refused.to_string() })))
}

/// The queue-transition actor for a verified reviewer. The real authority,
/// the permission to decide, was checked by `approval_reviewer::reviewer_of`,
/// which proved the reviewer holds the approval's declared role. The
/// queue's own tenant and self-approval checks run again on the reviewer's
/// real id and tenant. This is evidence carried into the transition, not a
/// fabricated grant.
fn reviewer_context(reviewer: &AuthActor, record: &ApprovalQueueRecord) -> ApprovalActorContext {
    ApprovalActorContext { actor_id: reviewer.id.clone(), tenant_id: reviewer.tenant_id.clone(), role: record.required_role.clone() }
}
