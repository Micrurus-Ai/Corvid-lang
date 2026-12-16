//! A decision this server began on an approval.
//!
//! Beginning, recording and giving back are the runtime's
//! (`corvid_runtime::approval_decision`), shared with a built server. This
//! file adds what only a server that takes several requests at once needs:
//! its own note of what it is deciding, taken first and released last, so
//! that a decision found under this server's name is known to be one it
//! began and never ended.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub(super) use corvid_runtime::approval_decision::CannotBegin;

use super::decision_claims::DecisionClaim;
use super::serve_state::ServeState;

/// A begun decision with this process's note of it. The decision is given
/// back or kept first, and the note is released after.
pub(super) struct BegunDecision {
    decision: corvid_runtime::approval_decision::BegunDecision,
    _claim: DecisionClaim,
}

impl Deref for BegunDecision {
    type Target = corvid_runtime::approval_decision::BegunDecision;
    fn deref(&self) -> &Self::Target {
        &self.decision
    }
}

impl DerefMut for BegunDecision {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.decision
    }
}

/// Begin a decision on approval `id` for this server.
pub(super) fn begin(state: &Arc<ServeState>, id: &str, tenant_id: &str) -> Result<BegunDecision, CannotBegin> {
    let Some(claim) = state.decision_claims.claim(id) else {
        return Err(CannotBegin::InProgress);
    };
    let decision =
        corvid_runtime::approval_decision::begin(&state.approval_queue, &state.decider, state.approvals_dir.as_deref(), id, tenant_id)?;
    Ok(BegunDecision { decision, _claim: claim })
}
