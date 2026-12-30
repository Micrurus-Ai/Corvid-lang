//! Whether a request held for approval ran, read from its record and its
//! audit trail.
//!
//! A request that, run on approval, never reached the call it was held
//! for did its work without the approval. Its record is closed as
//! [`NOT_NEEDED`], the one word every reader of the approval is given:
//! nobody approved it and nobody denied it.
//!
//! "denied" closes two endings: a reviewer said no and nothing ran; and
//! a decision a server began and never recorded, whose request may have
//! run. A queue written before `not_needed` was a status holds a third:
//! the request that did not need its approval, closed as `denied` with
//! [`NOT_NEEDED_REASON`]. Those rows stay as they were written, and
//! still read as having run. A person reading where their request
//! stands must not be told that work which happened did not, and be led
//! to send it again. The reasons the queue writes are kept here, so the
//! one that writes them and the one that reads them cannot drift.

use super::{ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::errors::RuntimeError;

/// The status of an approval whose request ran to its end without
/// reaching the call it was held for.
pub const NOT_NEEDED: &str = "not_needed";

/// The reason recorded when a request ran to its end without reaching
/// the call it was held for.
pub const NOT_NEEDED_REASON: &str = "not needed: the request ran without reaching the approved call";

/// What a reader of a [`NOT_NEEDED`] approval is told, in words: the
/// person who asked and a reviewer alike. It names no argument, which the
/// person who asked is not shown.
pub const NOT_NEEDED_DETAIL: &str = "This ran without needing approval, so nobody approved or denied it.";

/// How the reason recorded for an interrupted decision ends.
const MAY_HAVE_RUN: &str = "; its request may have run";

/// The reason recorded when the decision `begun_by` began was
/// interrupted and the approval is closed.
pub(super) fn interrupted_reason(begun_by: &str) -> String {
    format!("closed after the decision begun by decider `{begun_by}` was interrupted{MAY_HAVE_RUN}")
}

/// Whether a held request ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhetherItRan {
    Ran,
    DidNotRun,
    /// A server stopped while deciding it; nobody can say.
    MayHaveRun,
}

impl WhetherItRan {
    /// The word a JSON answer carries: `yes`, `no` or `unknown`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ran => "yes",
            Self::DidNotRun => "no",
            Self::MayHaveRun => "unknown",
        }
    }
}

impl ApprovalQueueRuntime {
    /// Whether `record`'s request ran: an approved request did, and so did
    /// one that did not need its approval; a pending or expired one did
    /// not; and a denied one is told apart by the reason its closing was
    /// recorded with. An approved step that a later
    /// step of its request follows did not finish the request: whether the
    /// request ran is the last step's (`steps`).
    pub fn whether_it_ran(&self, record: &ApprovalQueueRecord) -> Result<WhetherItRan, RuntimeError> {
        if record.status == "approved" {
            if let Some(last) = self.steps_of(&record.id)?.pop().filter(|last| last.id != record.id) {
                return self.whether_it_ran(&last);
            }
        }
        Ok(match record.status.as_str() {
            "approved" | NOT_NEEDED => WhetherItRan::Ran,
            "denied" => {
                let events = self.audit_events(&record.id)?;
                let closed = events.iter().rev().find(|event| event.status_after == "denied");
                match closed.and_then(|event| event.reason.as_deref()) {
                    // Written before `not_needed` was a status.
                    Some(NOT_NEEDED_REASON) => WhetherItRan::Ran,
                    Some(reason) if reason.ends_with(MAY_HAVE_RUN) => WhetherItRan::MayHaveRun,
                    _ => WhetherItRan::DidNotRun,
                }
            }
            _ => WhetherItRan::DidNotRun,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval_decider::ApprovalDecider;
    use crate::approval_queue::decision_in_progress::tests::{queued, reviewer};
    use crate::tracing::now_ms;

    fn ran(queue: &ApprovalQueueRuntime, id: &str) -> WhetherItRan {
        queue.whether_it_ran(&queue.get(id).unwrap().unwrap()).unwrap()
    }

    /// Each way an approval closes says whether its request ran; the
    /// ones that end `denied` are told apart, among them a request closed
    /// as not needed by a release that had no status for it.
    #[test]
    fn each_ending_says_whether_the_request_ran() {
        let dir = tempfile::tempdir().unwrap();
        let queue = ApprovalQueueRuntime::open(dir.path().join("approvals.sqlite")).unwrap();
        for id in ["waiting", "said_no", "approved", "not_needed", "not_needed_before", "interrupted"] {
            queued(&queue, id);
        }
        assert_eq!(ran(&queue, "waiting"), WhetherItRan::DidNotRun);

        queue.deny("said_no", "org-1", &reviewer(), Some("no")).unwrap();
        assert_eq!(ran(&queue, "said_no"), WhetherItRan::DidNotRun);

        queue.approve("approved", "org-1", &reviewer(), None).unwrap();
        assert_eq!(ran(&queue, "approved"), WhetherItRan::Ran);

        let decider = ApprovalDecider::alone().unwrap();
        queue.begin_decision("not_needed", "org-1", &decider, 1).unwrap();
        let closed = queue.close_begun_as_not_needed_at("not_needed", "org-1", &reviewer(), now_ms(), &decider).unwrap();
        assert_eq!(closed.status, NOT_NEEDED);
        assert_eq!(ran(&queue, "not_needed"), WhetherItRan::Ran);
        // Its audit trail says the same word, and why.
        let last = queue.audit_events("not_needed").unwrap().pop().unwrap();
        assert_eq!((last.event_kind.as_str(), last.status_after.as_str(), last.reason.as_deref()), (NOT_NEEDED, NOT_NEEDED, Some(NOT_NEEDED_REASON)));
        assert!(queue.audit_coverage("not_needed").unwrap().has_terminal_transition, "its closing is audited");
        // It is decided: no second decision begins on it.
        assert_eq!(queue.begin_decision("not_needed", "org-1", &decider, 2).unwrap(), crate::approval_queue::DecisionBegin::NotPending(NOT_NEEDED.to_string()));

        // As a release before `not_needed` closed it: denied, with the
        // reason. It is read as it was written, and as having run.
        queue.begin_decision("not_needed_before", "org-1", &decider, 1).unwrap();
        queue.deny_begun_at("not_needed_before", "org-1", &reviewer(), Some(NOT_NEEDED_REASON), now_ms(), &decider).unwrap();
        assert_eq!(queue.get("not_needed_before").unwrap().unwrap().status, "denied");
        assert_eq!(ran(&queue, "not_needed_before"), WhetherItRan::Ran);

        let stopped = ApprovalDecider::open(dir.path()).unwrap();
        let name = stopped.name().to_string();
        queue.begin_decision("interrupted", "org-1", &stopped, 1).unwrap();
        drop(stopped);
        queue.close_interrupted_decision("interrupted", "org-1", &reviewer(), &name, now_ms()).unwrap();
        assert_eq!(ran(&queue, "interrupted"), WhetherItRan::MayHaveRun);
    }
}
