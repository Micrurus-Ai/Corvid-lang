//! Whether a request held for approval ran, read from its record and its
//! audit trail.
//!
//! "denied" closes three different endings: a reviewer said no and
//! nothing ran; the request, run on approval, never reached the call that
//! needed it, so its work is done and the approval was not needed; and a
//! decision a server began and never recorded, whose request may have
//! run. A person reading where their request stands must not be told
//! that work which happened did not, and be led to send it again. The
//! reasons the queue writes for the last two are kept here, so the one
//! that writes them and the one that reads them cannot drift.

use super::{ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::errors::RuntimeError;

/// The reason recorded when a request ran to its end without reaching
/// the call it was held for.
pub const NOT_NEEDED_REASON: &str = "not needed: the request ran without reaching the approved call";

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
    /// Whether `record`'s request ran: an approved request did, a pending
    /// or expired one did not, and a denied one is told apart by the
    /// reason its closing was recorded with. An approved step that a later
    /// step of its request follows did not finish the request: whether the
    /// request ran is the last step's (`steps`).
    pub fn whether_it_ran(&self, record: &ApprovalQueueRecord) -> Result<WhetherItRan, RuntimeError> {
        if record.status == "approved" {
            if let Some(last) = self.steps_of(&record.id)?.pop().filter(|last| last.id != record.id) {
                return self.whether_it_ran(&last);
            }
        }
        Ok(match record.status.as_str() {
            "approved" => WhetherItRan::Ran,
            "denied" => {
                let events = self.audit_events(&record.id)?;
                let closed = events.iter().rev().find(|event| event.status_after == "denied");
                match closed.and_then(|event| event.reason.as_deref()) {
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
    /// three that end `denied` are told apart.
    #[test]
    fn each_ending_says_whether_the_request_ran() {
        let dir = tempfile::tempdir().unwrap();
        let queue = ApprovalQueueRuntime::open(dir.path().join("approvals.sqlite")).unwrap();
        for id in ["waiting", "said_no", "approved", "not_needed", "interrupted"] {
            queued(&queue, id);
        }
        assert_eq!(ran(&queue, "waiting"), WhetherItRan::DidNotRun);

        queue.deny("said_no", "org-1", &reviewer(), Some("no")).unwrap();
        assert_eq!(ran(&queue, "said_no"), WhetherItRan::DidNotRun);

        queue.approve("approved", "org-1", &reviewer(), None).unwrap();
        assert_eq!(ran(&queue, "approved"), WhetherItRan::Ran);

        let decider = ApprovalDecider::alone().unwrap();
        queue.begin_decision("not_needed", "org-1", &decider, 1).unwrap();
        queue.deny_begun_at("not_needed", "org-1", &reviewer(), Some(NOT_NEEDED_REASON), now_ms(), &decider).unwrap();
        assert_eq!(ran(&queue, "not_needed"), WhetherItRan::Ran);

        let stopped = ApprovalDecider::open(dir.path()).unwrap();
        let name = stopped.name().to_string();
        queue.begin_decision("interrupted", "org-1", &stopped, 1).unwrap();
        drop(stopped);
        queue.close_interrupted_decision("interrupted", "org-1", &reviewer(), &name, now_ms()).unwrap();
        assert_eq!(ran(&queue, "interrupted"), WhetherItRan::MayHaveRun);
    }
}
