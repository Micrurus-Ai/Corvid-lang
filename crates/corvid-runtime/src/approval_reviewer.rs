//! Who may decide a waiting approval over HTTP, and how a caller who may
//! not is answered.
//!
//! Every Corvid server decides `POST /__approvals/<id>/approve` and
//! `/deny` by [`reviewer_of`], so the servers cannot decide differently.
//! Its session and CSRF steps are [`route_policy::verify_session`], the
//! steps a route's `requires` takes: a rule added there reaches a reviewer
//! too. What only an approval needs is checked here: the reviewer is in
//! the approval's tenant, holds the role its source asks for and the
//! [`APPROVALS_DECIDE_PERMISSION`], and is not the person who asked.
//!
//! Every outcome is written to the audit record. The decision itself is
//! recorded by the queue transition the server runs next.

use std::collections::HashMap;

use crate::approval_queue::{ApprovalQueueRecord, ApprovalQueueRuntime, WhetherItRan};
use crate::route_policy::{self, PolicyRefusal, SessionCredentials};
use crate::{authorize_route, AuthActor, RouteAuthzOutcome, RoutePolicyRequirement, SessionAuthRuntime};

/// The permission a reviewer must hold to decide an approval. It is
/// declared like any other, in the identity block's `roles:`. There is no
/// built-in reviewer role and no anonymous fallback.
pub const APPROVALS_DECIDE_PERMISSION: &str = "approvals.decide";

/// A program's sign-in, as the reviewer check reads it.
#[derive(Clone, Copy)]
pub struct SignIn<'a> {
    pub auth: &'a SessionAuthRuntime,
    pub role_permissions: &'a HashMap<String, Vec<String>>,
    pub csrf_secret: &'a [u8],
}

/// A request to decide an approval that is not carried out, and why.
#[derive(Debug, Clone, PartialEq)]
pub enum ReviewerRefusal {
    /// No approval has this id.
    NotFound { id: String },
    /// The approval is no longer pending; `status` is how it ended, and
    /// `ran` whether its request ran, which "denied" alone does not say.
    AlreadyDecided { id: String, status: String, ran: WhetherItRan },
    /// The queue could not be read.
    QueueFailed { detail: String },
    /// The program declares no sign-in, so nobody can be a reviewer.
    NoSignIn,
    /// The session or its CSRF token was refused, as a route refuses it.
    Session(PolicyRefusal),
    /// A signed-in person who may not decide this approval.
    NotAllowed(&'static str),
    /// Another decision on the approval is being made now, by this server
    /// or another one sharing its store.
    DecisionInProgress { id: String },
    /// A decision on the approval was begun by a process that is gone,
    /// `since_ms` ago by the clock, so its request may have run. Approving
    /// is refused; a denial closes it.
    DecisionInterrupted { id: String, since_ms: u64 },
    /// The reviewer may decide, but the decision could not be written to
    /// the access record, so it is not made: the approval stays pending.
    /// An approval exists to leave a record of who decided.
    NotRecorded { detail: String },
}

/// What a person is told when the approval store cannot be read or
/// written. The cause goes to the server's log.
pub const APPROVAL_STORE_FAILED: &str = "the approvals could not be read or saved; the server's log says why";

/// What a reviewer is told when their decision cannot be recorded.
pub const DECISION_NOT_RECORDED: &str =
    "this decision could not be recorded, so it was not made, and the approval is still pending; try again shortly. The server's log says why";

impl ReviewerRefusal {
    /// What the server's operator should see in the log, beside the
    /// answer: the store's own error, when there is one.
    pub fn log_detail(&self) -> Option<&str> {
        match self {
            Self::QueueFailed { detail } | Self::NotRecorded { detail } => Some(detail),
            _ => None,
        }
    }

    /// The HTTP status the refusal is answered with.
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound { .. } => 404,
            Self::AlreadyDecided { .. } => 409,
            Self::QueueFailed { .. } | Self::NotRecorded { .. } => 500,
            Self::NoSignIn => 401,
            Self::Session(refusal) => refusal.status,
            Self::NotAllowed(_) => 403,
            Self::DecisionInProgress { .. } | Self::DecisionInterrupted { .. } => 409,
        }
    }

    /// The JSON body the refusal is answered with, by every server.
    pub fn public_json(&self) -> serde_json::Value {
        match self {
            Self::NotFound { id } => serde_json::json!({ "error": "approval_not_found", "id": id }),
            Self::AlreadyDecided { id, status, ran } => {
                serde_json::json!({ "error": "approval_already_decided", "id": id, "status": status, "ran": ran.as_str(), "detail": already_decided(status, *ran) })
            }
            // The store's own error names paths and internals; it goes to
            // the server's log (`log_detail`), never into the answer.
            Self::QueueFailed { .. } => serde_json::json!({ "error": "approval_queue_get_failed", "detail": APPROVAL_STORE_FAILED }),
            Self::NoSignIn => serde_json::json!({ "error": "approval decisions require an authenticated reviewer" }),
            Self::Session(refusal) => refusal.public_json(),
            Self::NotAllowed(reason) => serde_json::json!({ "error": reason }),
            Self::DecisionInProgress { id } => serde_json::json!({
                "error": "decision_in_progress",
                "id": id,
                "detail": "another decision on this approval is being made now; read the approval again to see how it ended",
            }),
            Self::NotRecorded { .. } => serde_json::json!({ "error": "approval_decision_not_recorded", "detail": DECISION_NOT_RECORDED }),
            Self::DecisionInterrupted { id, since_ms } => serde_json::json!({
                "error": "decision_interrupted",
                "id": id,
                "since_ms": since_ms,
                "detail": "a server stopped while deciding this approval, so its request may have run. Check whether it did. Then deny this approval to close it, and send the request again if it did not run.",
            }),
        }
    }
}

/// The verified reviewer of approval `id` and its still-pending record, or
/// the refusal.
///
/// Who is calling is settled before the approval is looked up. In order:
/// 1. and 2. the session and, for a request that changes something, its
///    CSRF token, by [`route_policy::verify_session`];
/// 3. they hold [`APPROVALS_DECIDE_PERMISSION`];
/// 4. the approval exists in their tenant (another tenant's reads as
///    missing) and is still pending;
/// 5. they hold the role the approval's source asks for;
/// 6. they are not the person who made the request;
/// 7. the decision is written to the access record. If it cannot be, the
///    decision is refused and the approval stays pending.
#[allow(clippy::too_many_arguments)]
pub fn reviewer_of(
    queue: &ApprovalQueueRuntime,
    sign_in: Option<SignIn<'_>>,
    id: &str,
    method: &str,
    credentials: SessionCredentials<'_>,
    trace: &str,
    at: u64,
) -> Result<(AuthActor, ApprovalQueueRecord), ReviewerRefusal> {
    // Who is calling is settled before the approval is looked up, so a
    // caller who may decide no approval learns nothing about this one:
    // not whether the id exists, nor how it ended.
    let Some(SignIn { auth, role_permissions, csrf_secret }) = sign_in else { return Err(ReviewerRefusal::NoSignIn) };
    let route = format!("POST /__approvals/{id}");
    let summary = format!("permission:{APPROVALS_DECIDE_PERMISSION}");

    let actor = route_policy::verify_session(auth, csrf_secret, method, &route, &summary, credentials, trace, at).map_err(ReviewerRefusal::Session)?;
    // A refusal that cannot be recorded is still a refusal; the gap is
    // said in the log.
    let audit = |allowed: bool| {
        auth.record_authorization_decision_or_say_why(&route, Some(&actor.id), Some(&actor.tenant_id), &summary, allowed, trace);
    };
    let refuse = |reason: &'static str| {
        audit(false);
        ReviewerRefusal::NotAllowed(reason)
    };

    // The role is checked against what the person holds now. It is never
    // taken from the record, which would be granting it to whoever asks.
    let roles = match auth.actor_roles(&actor.id) {
        Ok(roles) => roles,
        Err(_) => return Err(refuse("authorization failed")),
    };
    let requirement = RoutePolicyRequirement { authenticated: true, roles: Vec::new(), permissions: vec![APPROVALS_DECIDE_PERMISSION.to_string()] };
    if let RouteAuthzOutcome::Denied(_) = authorize_route(&roles, role_permissions, &requirement) {
        return Err(refuse("reviewer lacks the approvals.decide permission"));
    }

    // An approval of another tenant is answered as one that does not
    // exist, so an id is never confirmed across tenants.
    let record = match queue.get(id) {
        Ok(Some(record)) if record.tenant_id != actor.tenant_id => {
            audit(false);
            return Err(ReviewerRefusal::NotFound { id: id.to_string() });
        }
        Ok(Some(record)) if record.status == "pending" => record,
        Ok(Some(record)) => return Err(ReviewerRefusal::AlreadyDecided { id: id.to_string(), ran: queue.whether_it_ran(&record).unwrap_or(WhetherItRan::MayHaveRun), status: record.status }),
        Ok(None) => return Err(ReviewerRefusal::NotFound { id: id.to_string() }),
        Err(error) => return Err(ReviewerRefusal::QueueFailed { detail: error.to_string() }),
    };
    if !roles.iter().any(|role| role == &record.required_role) {
        return Err(refuse("reviewer lacks the approval's required role"));
    }
    // Separation of duties.
    if actor.id == record.requester_actor_id {
        return Err(refuse("a requester cannot decide their own approval"));
    }
    // A decision is made only once it is recorded.
    if let Err(error) = auth.record_authorization_decision(&route, Some(&actor.id), Some(&actor.tenant_id), &summary, true, trace) {
        return Err(ReviewerRefusal::NotRecorded { detail: error.to_string() });
    }
    Ok((actor, record))
}

/// How a request that can no longer be decided ended, in words, from its
/// approval's `status` and whether it ran: what a reviewer's browser is
/// shown, and what a program reads beside the two. A request that ran, or
/// may have, is never told as a plain denial: a person who reads that it
/// did not happen sends it again.
fn already_decided(status: &str, ran: WhetherItRan) -> &'static str {
    match (status, ran) {
        // A step that another step of its request follows.
        ("approved", WhetherItRan::DidNotRun) => "This was already approved. Its request has not run: it waited for another approval.",
        ("approved", _) => "This request was already approved.",
        ("denied", WhetherItRan::Ran) => "This request already ran without needing approval, so there is nothing to decide.",
        ("denied", WhetherItRan::MayHaveRun) => {
            "This request was closed after a server stopped while deciding it, so it may have run. Check whether it did before you send it again."
        }
        ("denied", WhetherItRan::DidNotRun) => "This request was already denied.",
        (status, _) => already_ended(status),
    }
}

/// The endings whose status alone says whether the request ran.
fn already_ended(status: &str) -> &'static str {
    match status {
        "expired" => "Nobody decided this request in time, so it expired.",
        crate::approval_queue::NOT_NEEDED => "This request already ran without needing approval, so there is nothing to decide.",
        _ => "This request was already decided.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_has_one_status_and_one_body() {
        let id = "apr-1".to_string();
        let cases = [
            (ReviewerRefusal::NotFound { id: id.clone() }, 404, serde_json::json!({ "error": "approval_not_found", "id": "apr-1" })),
            (
                ReviewerRefusal::AlreadyDecided { id, status: "denied".into(), ran: WhetherItRan::DidNotRun },
                409,
                serde_json::json!({ "error": "approval_already_decided", "id": "apr-1", "status": "denied", "ran": "no", "detail": "This request was already denied." }),
            ),
            (
                ReviewerRefusal::AlreadyDecided { id: "apr-1".to_string(), status: "not_needed".into(), ran: WhetherItRan::Ran },
                409,
                serde_json::json!({
                    "error": "approval_already_decided",
                    "id": "apr-1",
                    "status": "not_needed",
                    "ran": "yes",
                    "detail": "This request already ran without needing approval, so there is nothing to decide.",
                }),
            ),
            (ReviewerRefusal::NoSignIn, 401, serde_json::json!({ "error": "approval decisions require an authenticated reviewer" })),
            (ReviewerRefusal::Session(PolicyRefusal::UNAUTHENTICATED), 401, serde_json::json!({ "error": "authentication required" })),
            (ReviewerRefusal::NotAllowed("cross-tenant approval"), 403, serde_json::json!({ "error": "cross-tenant approval" })),
        ];
        for (refusal, status, body) in cases {
            assert_eq!(refusal.status(), status, "{refusal:?}");
            assert_eq!(refusal.public_json(), body, "{refusal:?}");
        }
    }

    /// "denied" also closes a request that ran, in a store an older release
    /// wrote, and one that may have run, when a server stopped while
    /// deciding it. Neither is told as a denial, and nor is a step called
    /// the whole request.
    #[test]
    fn a_request_that_ran_is_not_told_as_a_denial() {
        let told = |status: &str, ran| ReviewerRefusal::AlreadyDecided { id: "apr-1".into(), status: status.into(), ran }.public_json();
        for (status, ran, word, says) in [
            ("denied", WhetherItRan::Ran, "yes", "already ran"),
            ("denied", WhetherItRan::MayHaveRun, "unknown", "may have run. Check whether it did before you send it again"),
            ("approved", WhetherItRan::DidNotRun, "no", "has not run"),
        ] {
            let body = told(status, ran);
            let detail = body["detail"].as_str().unwrap();
            assert_eq!(body["ran"], word, "{body}");
            assert!(detail.contains(says) && !detail.contains("denied"), "{body}");
        }
        assert_eq!(told("approved", WhetherItRan::Ran)["detail"], "This request was already approved.");
        assert_eq!(told("expired", WhetherItRan::DidNotRun)["detail"], "Nobody decided this request in time, so it expired.");
    }

    /// A failure of the approval store keeps its own words for the log:
    /// they can name files and internals a caller must not see.
    #[test]
    fn a_store_failure_answers_without_the_stores_own_words() {
        let inner = "unable to open database file: /srv/app/data/approvals.sqlite";
        let refusal = ReviewerRefusal::QueueFailed { detail: inner.into() };
        assert_eq!(refusal.status(), 500);
        let answer = refusal.public_json().to_string();
        assert!(!answer.contains("approvals.sqlite") && !answer.contains("unable to open"), "{answer}");
        assert_eq!(refusal.public_json(), serde_json::json!({ "error": "approval_queue_get_failed", "detail": APPROVAL_STORE_FAILED }));
        assert_eq!(refusal.log_detail(), Some(inner), "the operator still sees the cause");
    }
}
