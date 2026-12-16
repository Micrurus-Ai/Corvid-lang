//! A decision this server began on an approval.
//!
//! Approving runs the held request before the decision is recorded. The
//! decision is begun first, in the approval queue's store, so that every
//! server sharing the store sees it and the request runs once
//! (`docs/proposals/an-approved-request-runs-once.md`). This file is the
//! server's side of that: begin, record, and give back on the way out.
//!
//! A decision that ends without being recorded is given back when it is
//! dropped, and the approval is pending again. One whose request ran and
//! whose record then failed is not given back: nobody may run it again,
//! so it stays begun and reads as interrupted.

use std::sync::Arc;

use corvid_runtime::approval_authorization::ApprovalActorContext;
use corvid_runtime::approval_decider::ApprovalDecider;
use corvid_runtime::approval_queue::DecisionBegin;
use corvid_runtime::approval_reviewer::ReviewerRefusal;
use corvid_runtime::errors::RuntimeError;

use super::decision_claims::DecisionClaim;
use super::serve_state::ServeState;

/// Why a decision could not be begun.
pub(super) enum CannotBegin {
    /// Another decision is being made now, here or on another server.
    InProgress,
    /// A decision was begun by `begun_by`, which is gone.
    Interrupted { begun_by: String, since_ms: u64 },
    /// The approval was decided meanwhile; this is its status.
    AlreadyDecided(String),
    /// The store could not be read or written.
    Store(String),
}

impl CannotBegin {
    /// The refusal a caller is answered with, in the runtime's words.
    pub(super) fn refusal(self, id: &str) -> ReviewerRefusal {
        let id = id.to_string();
        match self {
            Self::InProgress => ReviewerRefusal::DecisionInProgress { id },
            Self::Interrupted { since_ms, .. } => ReviewerRefusal::DecisionInterrupted { id, since_ms },
            Self::AlreadyDecided(status) => ReviewerRefusal::AlreadyDecided { id, status },
            Self::Store(detail) => ReviewerRefusal::QueueFailed { detail },
        }
    }
}

/// A begun decision. Dropped without a record, it is given back.
pub(super) struct BegunDecision {
    state: Arc<ServeState>,
    id: String,
    tenant_id: String,
    /// Whether the row in the store is this value's to give back.
    give_back: bool,
    /// This process's own note; released when the decision ends.
    _claim: DecisionClaim,
}

/// Begin a decision on approval `id` for this server.
pub(super) fn begin(state: &Arc<ServeState>, id: &str, tenant_id: &str) -> Result<BegunDecision, CannotBegin> {
    // This process's own note comes first: it is what tells a decision
    // this server is making from a row it failed to give back.
    let Some(claim) = state.decision_claims.claim(id) else {
        return Err(CannotBegin::InProgress);
    };
    let now = corvid_runtime::tracing::now_ms();
    match state.approval_queue.begin_decision(id, tenant_id, &state.decider, now) {
        Ok(DecisionBegin::Begun) => {
            Ok(BegunDecision { state: Arc::clone(state), id: id.to_string(), tenant_id: tenant_id.to_string(), give_back: true, _claim: claim })
        }
        Ok(DecisionBegin::NotPending(status)) => Err(CannotBegin::AlreadyDecided(status)),
        Ok(DecisionBegin::InProgress(begun)) => {
            // A row of this server's own name, with this process's note
            // free, is one it began and did not give back or record.
            let alive = begun.decider != state.decider.name()
                && state.approvals_dir.as_deref().is_some_and(|dir| ApprovalDecider::is_alive(dir, &begun.decider));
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
    pub(super) fn approve_after_running(&mut self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        self.give_back = false;
        let now = corvid_runtime::tracing::now_ms();
        self.state.approval_queue.approve_begun_at(&self.id, &self.tenant_id, actor, Some(reason), now, &self.state.decider).map(|_| ())
    }

    /// Record the decision as denied, after its request ran to its end
    /// without needing the approval. Kept begun if the record fails, as
    /// for [`Self::approve_after_running`].
    pub(super) fn deny_after_running(&mut self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        self.give_back = false;
        self.deny_now(actor, reason)
    }

    /// Record the decision as denied; nothing ran. If the record fails
    /// the decision is given back and the approval is pending again.
    pub(super) fn deny(&mut self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        let denied = self.deny_now(actor, reason);
        if denied.is_ok() {
            self.give_back = false;
        }
        denied
    }

    fn deny_now(&self, actor: &ApprovalActorContext, reason: &str) -> Result<(), RuntimeError> {
        let now = corvid_runtime::tracing::now_ms();
        self.state.approval_queue.deny_begun_at(&self.id, &self.tenant_id, actor, Some(reason), now, &self.state.decider).map(|_| ())
    }
}

impl Drop for BegunDecision {
    fn drop(&mut self) {
        if !self.give_back {
            return;
        }
        if let Err(e) = self.state.approval_queue.give_back_decision(&self.id, &self.state.decider) {
            // The row stays, under this server's name with its note free,
            // so the approval reads as interrupted and a denial closes it.
            eprintln!("corvid serve: could not give back the decision on approval `{}`: {e}", self.id);
        }
    }
}
