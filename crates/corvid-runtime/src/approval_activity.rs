//! What an approval's decision writes on the activity record of the call
//! it held, for every Corvid server.
//!
//! An action call that reached `approve` is recorded with its approval
//! pending. The reviewer's decision sets the approval, and the run it
//! releases sets the execution. `corvid serve` and a built server's runner
//! write both here, so a person reads the same record whichever server
//! decided it. Each run a decision releases is charged to the record too.

use crate::activity::{ActivityStore, Approval, Execution, RunCost};
use crate::approval_decisions::Ran;
use crate::RuntimeError;

/// How a reviewer's decision on an approval ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reviewed {
    /// The reviewer said yes, and the request reached what they approved.
    Approved,
    /// The reviewer said no. The request never runs.
    Denied,
    /// The reviewer said yes, and the request ran to its end without
    /// reaching the call it was held for: nothing was approved.
    NotNeeded,
}

impl Reviewed {
    /// The status the record's approval is given: the approval queue's
    /// own word for the same ending.
    pub fn status(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::NotNeeded => crate::approval_queue::NOT_NEEDED,
        }
    }
}

/// Record how `reviewer`'s decision on approval `approval_id` ended, at
/// `at_ms`. A denied call's execution is refused: it will never run. A
/// call with no record (a route's, not an action's) is left alone.
pub fn reviewed(store: &ActivityStore, approval_id: &str, reviewer: &str, decision: Reviewed, at_ms: u64) -> Result<(), RuntimeError> {
    let Some(id) = store.by_approval(approval_id)? else { return Ok(()) };
    store.set_approval(&id, &Approval { id: approval_id.into(), status: decision.status().into(), reviewer: Some(reviewer.into()), at_ms: Some(at_ms) })?;
    if decision == Reviewed::Denied {
        store.set_execution(&id, &Execution::Refused { at_ms, reason: "the reviewer denied it".into() })?;
    }
    Ok(())
}

/// Record that the call approval `approval_id` held now waits for its
/// request's next step, approval `next_id`: the record's approval is that
/// step, pending, and the run it releases sets the execution. A call with
/// no record is left alone.
pub fn waits_for_next_step(store: &ActivityStore, approval_id: &str, next_id: &str) -> Result<(), RuntimeError> {
    let Some(id) = store.by_approval(approval_id)? else { return Ok(()) };
    store.set_approval(&id, &Approval { id: next_id.into(), status: "pending".into(), reviewer: None, at_ms: None })
}

/// Add what one run approval `approval_id` released spent on models to
/// the entry of the call it held, so the entry's cost is what the request
/// spent across all its runs: the run that stopped for the approval, and
/// each run a reviewer's approval released, however it ended. A call that
/// a run serves from the request's record (`crate::held_record`) was paid
/// for by the run that made it and costs this run nothing. A call with no
/// record is left alone.
pub fn charge_run(store: &ActivityStore, approval_id: &str, cost: &RunCost) -> Result<(), RuntimeError> {
    let Some(id) = store.by_approval(approval_id)? else { return Ok(()) };
    store.charge(&id, cost)
}

/// Record the run approval `approval_id` released: its execution, apart
/// from the approval.
pub fn ran_after_approval(store: &ActivityStore, approval_id: &str, ran: &Ran, at_ms: u64) -> Result<(), RuntimeError> {
    let Some(id) = store.by_approval(approval_id)? else { return Ok(()) };
    let execution = match ran {
        Ran::Answered { encoded, returned_error, .. } => {
            let encoded = encoded.clone().unwrap_or_else(|reason| serde_json::json!({ "public": reason }));
            Execution::answered(encoded, *returned_error, at_ms)
        }
        Ran::Failed { detail } => Execution::failed_to_answer(detail, at_ms),
    };
    store.set_execution(&id, &execution)
}
