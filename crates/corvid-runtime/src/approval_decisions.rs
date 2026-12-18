//! Approving and denying an approval, for every Corvid server.
//!
//! What `POST /__approvals/<id>/approve` and `/deny` answer is decided here,
//! once (`docs/proposals/native-callers.md`, "Deciding, in the runtime"). A
//! server gives what only it can do through [`DecisionServer`]: begin a
//! decision under its own note, read the request it holds, check that the
//! person who asked may still ask, run the held request, shape and keep
//! the answer, record its activity and log. `corvid serve` runs the held
//! request in the interpreter; a built server's runner calls the handler
//! it was compiled with.
//!
//! Both steps start from a reviewer already verified for this approval
//! (`approval_reviewer::reviewer_of`) and its still-pending record.

use std::ops::DerefMut;
use std::sync::Arc;

use crate::approval_authorization::ApprovalActorContext;
use crate::approval_decision::{BegunDecision, CannotBegin};
use crate::approval_queue::{ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::approval_reviewer::ReviewerRefusal;
use crate::granted_approval::{GrantedApprover, NotGranted};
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
    /// why it could not be, and whether the result is an error the
    /// handler returned.
    Answered { encoded: Result<serde_json::Value, String>, returned_error: bool },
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
    /// Begin a decision on approval `id`.
    fn begin(&self, id: &str, tenant_id: &str) -> Result<Self::Decision, CannotBegin>;
    /// The request held for approval `id`, read back against the program
    /// as it is now. `None`: nothing is held for it.
    fn held(&self, id: &str) -> Option<Result<Self::Held, CannotRestore>>;
    /// The handler a held request calls.
    fn handler_of<'a>(&self, held: &'a Self::Held) -> &'a str;
    /// Drop the request held for `id`; it will never run.
    fn drop_held(&self, id: &str);
    /// Note why the held request for `id` did not run, for a reviewer who
    /// reads the approval.
    fn held_failed(&self, id: &str, detail: &str);
    /// Whether the person who made `record`'s request may still make it,
    /// read fresh: a reviewer's yes never lends authority they have lost.
    fn may_still_ask(&self, handler: &str, record: &ApprovalQueueRecord) -> bool;
    /// Run a held request under `approver`, which says yes to the one call
    /// the reviewer was shown, once.
    async fn run(&self, held: Self::Held, approver: Arc<GrantedApprover>) -> Ran;
    /// The answer to a decided run, `status` (`approved` or `not_needed`)
    /// with its `detail` and `result`, shaped as this server answers a
    /// handler's result and kept for the requester to read.
    fn decided_answer(&self, record: &ApprovalQueueRecord, handler: &str, status: &str, detail: Option<String>, result: serde_json::Value) -> serde_json::Value;
    /// Record that `reviewer` decided approval `id`.
    fn reviewed(&self, id: &str, reviewer: &str, approved: bool);
    /// Record the run an approval released.
    fn ran_after_approval(&self, id: &str, handler: &str, ran: &Ran);
    /// Log a failure whose cause stays out of the answer.
    fn log_internal(&self, route: &str, code: &str, cause: &str);
}

/// What is asked, written as the source wrote it: `CloseAsRefunded(7,
/// "charged twice")`. A record or a list argument is its JSON.
pub fn call_text(action: &str, arguments: &[serde_json::Value]) -> String {
    let written: Vec<String> = arguments.iter().map(|argument| argument.to_string()).collect();
    format!("{action}({})", written.join(", "))
}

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
    let granted = Arc::new(GrantedApprover::new(record.action.clone(), shown.clone()));
    let ran = server.run(held, granted.clone()).await;

    // The request asked for something the reviewer was not shown, or did
    // not reach what they approved. It is not recorded as approved, and
    // stays pending for a reviewer to deny; the person sends it again.
    if let Some(changed) = no_longer_as_shown(&granted, &record.action, &shown) {
        server.held_failed(id, &changed);
        return Answer::new(409, serde_json::json!({ "error": "approval_changed", "id": id, "detail": changed, "approval_status": "pending" }));
    }

    let route = format!("POST /__approvals/{id}/approve");
    match ran {
        // The request ran to its end without reaching the approved call:
        // what it does no longer needs approval. Its work is done, so it
        // must not stay held to be run again. Nothing was approved, and
        // the record says so: the approval is closed as not needed.
        Ran::Answered { encoded, returned_error } if !granted.used() => {
            let result = answered_result(&encoded);
            let actor = reviewer_context(reviewer, record);
            if let Err(e) = decision.deny_after_running(&actor, crate::approval_queue::NOT_NEEDED_REASON) {
                return store_failure(server, &route, "approval_transition_failed", &e, serde_json::json!({ "handler_outcome": "succeeded" }));
            }
            server.drop_held(id);
            server.ran_after_approval(id, &handler, &Ran::Answered { encoded, returned_error });
            let detail = format!("the request ran without asking for `{}`, so nothing was approved", call_text(&record.action, &shown));
            Answer::new(200, server.decided_answer(record, &handler, "not_needed", Some(detail), result))
        }
        Ran::Answered { encoded, returned_error } => {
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
            server.reviewed(id, &reviewer.id, true);
            server.ran_after_approval(id, &handler, &Ran::Answered { encoded, returned_error });
            Answer::new(200, server.decided_answer(record, &handler, "approved", None, result))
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
    server.reviewed(id, &reviewer.id, false);
    Answer::new(200, serde_json::json!({ "status": "denied", "id": id }))
}

/// A run's result as a decided answer holds it: what could not be encoded
/// is named, not sent.
fn answered_result(encoded: &Result<serde_json::Value, String>) -> serde_json::Value {
    encoded.clone().unwrap_or_else(|reason| serde_json::json!({ "error": "unencodable_response", "detail": reason }))
}

/// Why a re-run asked for something the reviewer did not approve, in
/// words for them; `None` when it asked for nothing else.
fn no_longer_as_shown(granted: &GrantedApprover, action: &str, shown: &[serde_json::Value]) -> Option<String> {
    let approved = call_text(action, shown);
    let next = "Deny this approval and ask the person to send the request again";
    match granted.not_granted() {
        Some(NotGranted::Other { label, arguments }) => Some(format!(
            "the request did not run as shown: it was approved as `{approved}` and now asks for `{}`, which nobody was shown. {next}.",
            call_text(&label, &arguments)
        )),
        Some(NotGranted::Again) => {
            Some(format!("the request did not run as shown: it asked for `{approved}` a second time, and it was approved once. {next}."))
        }
        None => None,
    }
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
