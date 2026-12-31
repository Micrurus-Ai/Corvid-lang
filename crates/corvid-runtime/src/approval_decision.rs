//! A decision begun on an approval, for any server.
//!
//! Approving runs the held request before the decision is recorded. The
//! decision is begun first, in the approval queue's store, so that every
//! process sharing the store sees it and the request runs once
//! (`docs/proposals/an-approved-request-runs-once.md`). This is the one
//! implementation of begin, record and give back: `corvid serve` calls it
//! with the decider it keeps for its life, and a server that runs one
//! process per request calls it with a decider made for that run.
//!
//! A decision that ends without being recorded is given back when it is
//! dropped, and the approval is pending again. One whose request ran and
//! whose record then failed is not given back: nobody may run it again,
//! so it stays begun and reads as interrupted.

use std::path::Path;
use std::sync::Arc;

use crate::approval_authorization::ApprovalActorContext;
use crate::approval_decider::ApprovalDecider;
use crate::approval_queue::{ApprovalQueueRuntime, DecisionBegin, WhetherItRan};
use crate::approval_reviewer::ReviewerRefusal;
use crate::errors::RuntimeError;
use crate::tracing::now_ms;

/// Why a decision could not be begun.
#[derive(Debug)]
pub enum CannotBegin {
    /// Another decision is being made now by a decider that is alive.
    InProgress,
    /// A decision was begun by `begun_by`, which is gone.
    Interrupted { begun_by: String, since_ms: u64 },
    /// The approval was decided meanwhile; this is its status, and whether
    /// its request ran.
    AlreadyDecided(String, WhetherItRan),
    /// The store could not be read or written.
    Store(String),
}

impl CannotBegin {
    /// The refusal a caller is answered with.
    pub fn refusal(self, id: &str) -> ReviewerRefusal {
        let id = id.to_string();
        match self {
            Self::InProgress => ReviewerRefusal::DecisionInProgress { id },
            Self::Interrupted { since_ms, .. } => ReviewerRefusal::DecisionInterrupted { id, since_ms },
            Self::AlreadyDecided(status, ran) => ReviewerRefusal::AlreadyDecided { id, status, ran },
            Self::Store(detail) => ReviewerRefusal::QueueFailed { detail },
        }
    }
}

/// A begun decision. Dropped without a record, it is given back.
pub struct BegunDecision {
    queue: Arc<ApprovalQueueRuntime>,
    decider: Arc<ApprovalDecider>,
    id: String,
    tenant_id: String,
    /// Whether the row in the store is this value's to give back.
    give_back: bool,
}

/// Begin a decision on approval `id` for `decider`.
///
/// `data_dir` is the directory the queue is kept in, where another
/// decider is found alive or gone; `None` for a queue in this process's
/// memory.
///
/// The caller must not be deciding `id` with this same decider already. A
/// decision found begun under `decider`'s own name is therefore one it
/// began and never gave back or recorded, and reads as interrupted. A
/// server that takes several requests at once keeps its own note of what
/// it is deciding and checks it before calling this.
pub fn begin(
    queue: &Arc<ApprovalQueueRuntime>,
    decider: &Arc<ApprovalDecider>,
    data_dir: Option<&Path>,
    id: &str,
    tenant_id: &str,
) -> Result<BegunDecision, CannotBegin> {
    match queue.begin_decision(id, tenant_id, decider, now_ms()) {
        Ok(DecisionBegin::Begun) => Ok(BegunDecision {
            queue: Arc::clone(queue),
            decider: Arc::clone(decider),
            id: id.to_string(),
            tenant_id: tenant_id.to_string(),
            give_back: true,
        }),
        Ok(DecisionBegin::NotPending(status)) => {
            let record = queue.get(id).ok().flatten();
            let ran = record.and_then(|record| queue.whether_it_ran(&record).ok()).unwrap_or(WhetherItRan::MayHaveRun);
            Err(CannotBegin::AlreadyDecided(status, ran))
        }
        Ok(DecisionBegin::InProgress(begun)) => {
            let alive = begun.decider != decider.name() && data_dir.is_some_and(|dir| ApprovalDecider::is_alive(dir, &begun.decider));
            if alive {
                Err(CannotBegin::InProgress)
            } else {
                Err(CannotBegin::Interrupted { begun_by: begun.decider, since_ms: begun.since_ms })
            }
        }
        Err(e) => Err(CannotBegin::Store(e.to_string())),
    }
}

impl BegunDecision {
    /// Record the decision as approved, after its request ran. If the
    /// record fails the decision stays begun: the request ran, so it must
    /// not become pending again.
    pub fn approve_after_running(&mut self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        self.give_back = false;
        self.queue.approve_begun_at(&self.id, &self.tenant_id, actor, Some(reason), now_ms(), &self.decider).map(|_| ())
    }

    /// Record the decision as not needed, after its request ran to its
    /// end without reaching the call it was held for. This is the one
    /// place that ending is written, for every server. Kept begun if the
    /// record fails, as for [`Self::approve_after_running`].
    pub fn close_as_not_needed(&mut self, actor: &ApprovalActorContext) -> Result<(), RuntimeError> {
        self.give_back = false;
        self.queue.close_begun_as_not_needed_at(&self.id, &self.tenant_id, actor, now_ms(), &self.decider).map(|_| ())
    }

    /// Record the decision as denied; nothing ran. If the record fails
    /// the decision is given back and the approval is pending again.
    pub fn deny(&mut self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        let denied = self.deny_now(actor, reason);
        if denied.is_ok() {
            self.give_back = false;
        }
        denied
    }

    fn deny_now(&self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        self.queue.deny_begun_at(&self.id, &self.tenant_id, actor, Some(reason), now_ms(), &self.decider).map(|_| ())
    }
}

impl Drop for BegunDecision {
    fn drop(&mut self) {
        if !self.give_back {
            return;
        }
        if let Err(e) = self.queue.give_back_decision(&self.id, &self.decider) {
            // The row stays under this decider's name, so the approval
            // reads as interrupted and a denial closes it.
            say!("could not give back the decision on approval `{}`: {e}", self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval_queue::{ApprovalContractRecord, ApprovalCreate};

    fn queue_with(id: &str, dir: Option<&Path>) -> Arc<ApprovalQueueRuntime> {
        let queue = match dir {
            Some(dir) => ApprovalQueueRuntime::open(dir.join("approvals.sqlite")).unwrap(),
            None => ApprovalQueueRuntime::open_in_memory().unwrap(),
        };
        let contract = ApprovalContractRecord {
            id: "contract-1".to_string(),
            version: "v1".to_string(),
            action: "Refund".to_string(),
            target_kind: "order".to_string(),
            target_id: "order-1".to_string(),
            tenant_id: "org-1".to_string(),
            required_role: "Reviewer".to_string(),
            max_cost_usd: corvid_decimal::Decimal::parse("0.25").unwrap(),
            data_class: "private".to_string(),
            irreversible: true,
            expires_ms: now_ms().saturating_add(60_000),
            replay_key: "replay-1".to_string(),
            created_ms: 0,
        };
        queue
            .create(ApprovalCreate {
                id: id.to_string(),
                tenant_id: "org-1".to_string(),
                requester_actor_id: "user-1".to_string(),
                contract,
                risk_level: "external_side_effect".to_string(),
                trace_id: "trace-1".to_string(),
            })
            .unwrap();
        Arc::new(queue)
    }

    fn reviewer() -> ApprovalActorContext {
        ApprovalActorContext { actor_id: "reviewer-1".to_string(), tenant_id: "org-1".to_string(), role: "Reviewer".to_string() }
    }

    fn status(queue: &ApprovalQueueRuntime) -> String {
        queue.get("a").unwrap().unwrap().status
    }

    #[test]
    fn dropped_without_a_record_it_is_given_back() {
        let queue = queue_with("a", None);
        let (first, second) = (Arc::new(ApprovalDecider::alone().unwrap()), Arc::new(ApprovalDecider::alone().unwrap()));
        let begun = begin(&queue, &first, None, "a", "org-1").expect("begun");
        // With no directory, another decider cannot be shown alive.
        assert!(matches!(begin(&queue, &second, None, "a", "org-1"), Err(CannotBegin::Interrupted { .. })));
        drop(begun);
        assert_eq!(queue.decision_in_progress("a").unwrap(), None);
        assert!(begin(&queue, &second, None, "a", "org-1").is_ok(), "pending again for anyone");
    }

    #[test]
    fn a_live_decider_elsewhere_is_in_progress_and_a_gone_one_is_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let queue = queue_with("a", Some(dir.path()));
        let first = Arc::new(ApprovalDecider::open(dir.path()).unwrap());
        let second = Arc::new(ApprovalDecider::open(dir.path()).unwrap());
        let mut begun = begin(&queue, &first, Some(dir.path()), "a", "org-1").expect("begun");
        assert!(matches!(begin(&queue, &second, Some(dir.path()), "a", "org-1"), Err(CannotBegin::InProgress)));

        // The request ran, and the process ended before the record: the
        // decision is kept, and its decider is gone.
        begun.give_back = false;
        let name = first.name().to_string();
        drop(begun);
        drop(first);
        match begin(&queue, &second, Some(dir.path()), "a", "org-1") {
            Err(CannotBegin::Interrupted { begun_by, .. }) => assert_eq!(begun_by, name),
            other => panic!("expected interrupted, got {:?}", other.map(|_| "begun")),
        }
        assert_eq!(status(&queue), "pending");
    }

    #[test]
    fn a_record_ends_it_and_a_later_begin_is_told_how() {
        let queue = queue_with("a", None);
        let decider = Arc::new(ApprovalDecider::alone().unwrap());
        let mut begun = begin(&queue, &decider, None, "a", "org-1").expect("begun");
        begun.approve_after_running(&reviewer(), "approved").unwrap();
        drop(begun);
        assert_eq!(status(&queue), "approved");
        assert!(matches!(begin(&queue, &decider, None, "a", "org-1"), Err(CannotBegin::AlreadyDecided(status, WhetherItRan::Ran)) if status == "approved"));
    }

    /// A decision found under the caller's own name is one it began and
    /// never ended: it is not taken up again.
    #[test]
    fn a_decision_left_under_the_deciders_own_name_is_interrupted() {
        let queue = queue_with("a", None);
        let decider = Arc::new(ApprovalDecider::alone().unwrap());
        let mut begun = begin(&queue, &decider, None, "a", "org-1").expect("begun");
        begun.give_back = false;
        drop(begun);
        assert!(matches!(begin(&queue, &decider, None, "a", "org-1"), Err(CannotBegin::Interrupted { .. })));
    }
}
