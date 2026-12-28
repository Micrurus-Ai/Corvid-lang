//! One decision at a time per approval, kept in the approval's own store.
//!
//! Approving runs the held request before the decision is recorded, so
//! that a request that fails stays pending and can be approved again.
//! Between the two the approval still reads `pending`. A decision is
//! therefore begun first: one row here per approval being decided, with
//! the decider and since when. Every process sharing the store reads it,
//! so two servers on one data directory cannot both run the request.
//!
//! A row is removed in the transaction that records the decision, or
//! given back when the request did not run to a decision. It is never
//! removed for a decider that is gone: nobody can tell whether the
//! request ran, so the approval reads as interrupted and only a person's
//! denial closes it ([`ApprovalQueueRuntime::close_interrupted_decision`]).

use super::{sqlite_error, validate_value, ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::approval_authorization::{ApprovalActorContext, ApprovalTransitionKind};
use crate::approval_decider::ApprovalDecider;
use crate::errors::RuntimeError;
use rusqlite::{params, OptionalExtension, TransactionBehavior};

pub(super) const TABLE: &str = "create table if not exists approval_decisions_in_progress (
    approval_id text primary key,
    tenant_id text not null,
    decider text not null,
    since_ms integer not null
);";

/// A decision that was begun and is not recorded yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionInProgress {
    pub approval_id: String,
    /// The name of the decider that began it.
    pub decider: String,
    pub since_ms: u64,
}

/// What beginning a decision found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionBegin {
    /// The decision is this decider's: run the request, then record.
    Begun,
    /// Another decision was begun first and is not recorded.
    InProgress(DecisionInProgress),
    /// The approval is already decided; this is its status.
    NotPending(String),
}

impl ApprovalQueueRuntime {
    /// Begin a decision on approval `id` for `decider`. The read and the
    /// write are one transaction, so of two deciders that begin together,
    /// in one process or two, exactly one is told [`DecisionBegin::Begun`].
    pub fn begin_decision(
        &self,
        id: &str,
        tenant_id: &str,
        decider: &ApprovalDecider,
        at_ms: u64,
    ) -> Result<DecisionBegin, RuntimeError> {
        validate_value("approval id", id)?;
        validate_value("tenant id", tenant_id)?;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sqlite_error)?;
        let status: Option<String> = tx
            .query_row("select status from approval_queue where id = ?1 and tenant_id = ?2", params![id, tenant_id], |row| row.get(0))
            .optional()
            .map_err(sqlite_error)?;
        let Some(status) = status else {
            return Err(RuntimeError::Other(format!("approval `{id}` not found")));
        };
        if status != "pending" {
            return Ok(DecisionBegin::NotPending(status));
        }
        if let Some(begun) = in_progress_tx(&tx, id)? {
            return Ok(DecisionBegin::InProgress(begun));
        }
        tx.execute(
            "insert into approval_decisions_in_progress (approval_id, tenant_id, decider, since_ms) values (?1, ?2, ?3, ?4)",
            params![id, tenant_id, decider.name(), at_ms as i64],
        )
        .map_err(sqlite_error)?;
        tx.commit().map_err(sqlite_error)?;
        Ok(DecisionBegin::Begun)
    }

    /// Give back a decision `decider` began and did not record: the
    /// request failed, or was refused before it ran. The approval is
    /// pending again for anyone. Giving back what this decider did not
    /// begin changes nothing.
    pub fn give_back_decision(&self, id: &str, decider: &ApprovalDecider) -> Result<(), RuntimeError> {
        self.conn
            .lock()
            .unwrap()
            .execute("delete from approval_decisions_in_progress where approval_id = ?1 and decider = ?2", params![id, decider.name()])
            .map_err(sqlite_error)?;
        Ok(())
    }

    /// The decision in progress on approval `id`, if there is one.
    pub fn decision_in_progress(&self, id: &str) -> Result<Option<DecisionInProgress>, RuntimeError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sqlite_error)?;
        in_progress_tx(&tx, id)
    }

    /// Record the decision `decider` began as approved.
    pub fn approve_begun_at(
        &self,
        id: &str,
        tenant_id: &str,
        actor: &ApprovalActorContext,
        reason: Option<&str>,
        at_ms: u64,
        decider: &ApprovalDecider,
    ) -> Result<ApprovalQueueRecord, RuntimeError> {
        self.transition_status_at(id, tenant_id, actor, ApprovalTransitionKind::Approve, "approved", "approved", reason, at_ms, Some(decider.name()))
    }

    /// Record the decision `decider` began as denied.
    pub fn deny_begun_at(
        &self,
        id: &str,
        tenant_id: &str,
        actor: &ApprovalActorContext,
        reason: Option<&str>,
        at_ms: u64,
        decider: &ApprovalDecider,
    ) -> Result<ApprovalQueueRecord, RuntimeError> {
        self.transition_status_at(id, tenant_id, actor, ApprovalTransitionKind::Deny, "denied", "denied", reason, at_ms, Some(decider.name()))
    }

    /// Record the decision `decider` began as not needed: its request ran
    /// to its end without reaching the call it was held for, so nobody
    /// approved it and nobody denied it. Who may record it is who may
    /// deny: the run was begun while approving was allowed, and its work is
    /// done whether or not the approval's time has since passed.
    pub fn close_begun_as_not_needed_at(
        &self,
        id: &str,
        tenant_id: &str,
        actor: &ApprovalActorContext,
        at_ms: u64,
        decider: &ApprovalDecider,
    ) -> Result<ApprovalQueueRecord, RuntimeError> {
        use super::whether_it_ran::{NOT_NEEDED, NOT_NEEDED_REASON};
        self.transition_status_at(id, tenant_id, actor, ApprovalTransitionKind::Deny, NOT_NEEDED, NOT_NEEDED, Some(NOT_NEEDED_REASON), at_ms, Some(decider.name()))
    }

    /// Close, as denied, an approval whose decision was begun by
    /// `begun_by` and never recorded. The caller has found that decider
    /// gone ([`ApprovalDecider::is_alive`]). The audit record names it and
    /// says the request may have run. Refused when the decision in
    /// progress is no longer that one.
    pub fn close_interrupted_decision(
        &self,
        id: &str,
        tenant_id: &str,
        actor: &ApprovalActorContext,
        begun_by: &str,
        at_ms: u64,
    ) -> Result<ApprovalQueueRecord, RuntimeError> {
        let reason = super::whether_it_ran::interrupted_reason(begun_by);
        self.transition_status_at(id, tenant_id, actor, ApprovalTransitionKind::Deny, "denied", "denied", Some(&reason), at_ms, Some(begun_by))
    }
}

/// Inside the transaction that records a decision on approval `id`:
/// remove the row of the decider that began it, or, for a decision that
/// was never begun (`begun_by` is `None`), refuse while one is in
/// progress.
pub(super) fn settle_tx(tx: &rusqlite::Transaction<'_>, id: &str, begun_by: Option<&str>) -> Result<(), RuntimeError> {
    match begun_by {
        Some(decider) => {
            let removed = tx
                .execute("delete from approval_decisions_in_progress where approval_id = ?1 and decider = ?2", params![id, decider])
                .map_err(sqlite_error)?;
            if removed != 1 {
                return Err(RuntimeError::Other(format!("the decision on approval `{id}` was not begun by this decider")));
            }
        }
        None => {
            if in_progress_tx(tx, id)?.is_some() {
                return Err(RuntimeError::Other(format!(
                    "a decision on approval `{id}` is in progress; read the approval again to see how it ended"
                )));
            }
        }
    }
    Ok(())
}

fn in_progress_tx(tx: &rusqlite::Transaction<'_>, id: &str) -> Result<Option<DecisionInProgress>, RuntimeError> {
    tx.query_row(
        "select approval_id, decider, since_ms from approval_decisions_in_progress where approval_id = ?1",
        params![id],
        |row| Ok(DecisionInProgress { approval_id: row.get(0)?, decider: row.get(1)?, since_ms: row.get::<_, i64>(2)? as u64 }),
    )
    .optional()
    .map_err(sqlite_error)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::approval_queue::{ApprovalContractRecord, ApprovalCreate};
    use crate::tracing::now_ms;

    pub(crate) fn queued(queue: &ApprovalQueueRuntime, id: &str) {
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
                trace_id: format!("trace-{id}"),
            })
            .unwrap();
    }

    pub(crate) fn reviewer() -> ApprovalActorContext {
        ApprovalActorContext { actor_id: "reviewer-1".to_string(), tenant_id: "org-1".to_string(), role: "Reviewer".to_string() }
    }

    fn status(queue: &ApprovalQueueRuntime, id: &str) -> String {
        queue.get(id).unwrap().unwrap().status
    }

    /// The fault this holds: two servers on one data directory each read
    /// `pending` and each ran the request. Two connections to one file,
    /// beginning together on many approvals, must each time give the
    /// decision to exactly one.
    #[test]
    fn two_servers_on_one_store_beginning_together_give_the_decision_to_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("approvals.sqlite");
        let first = ApprovalQueueRuntime::open(&path).unwrap();
        let second = ApprovalQueueRuntime::open(&path).unwrap();
        let ids: Vec<String> = (0..40).map(|n| format!("approval-{n}")).collect();
        for id in &ids {
            queued(&first, id);
        }
        let go = std::sync::Barrier::new(2);
        let begun_by = |queue: &ApprovalQueueRuntime| -> Vec<bool> {
            let decider = ApprovalDecider::alone().unwrap();
            ids.iter()
                .map(|id| {
                    // Both wait here, so each approval is begun by the two at once.
                    go.wait();
                    queue.begin_decision(id, "org-1", &decider, now_ms()).unwrap() == DecisionBegin::Begun
                })
                .collect()
        };
        let (a, b) = std::thread::scope(|scope| {
            let a = scope.spawn(|| begun_by(&first));
            let b = scope.spawn(|| begun_by(&second));
            (a.join().unwrap(), b.join().unwrap())
        });
        for (n, id) in ids.iter().enumerate() {
            assert!(a[n] != b[n], "{id}: begun by the first: {}, by the second: {}", a[n], b[n]);
        }
    }

    #[test]
    fn a_second_decider_is_told_who_began_and_since_when() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        queued(&queue, "a");
        let (first, second) = (ApprovalDecider::alone().unwrap(), ApprovalDecider::alone().unwrap());
        assert_eq!(queue.begin_decision("a", "org-1", &first, 1_000).unwrap(), DecisionBegin::Begun);
        let begun = DecisionInProgress { approval_id: "a".to_string(), decider: first.name().to_string(), since_ms: 1_000 };
        assert_eq!(queue.begin_decision("a", "org-1", &second, 2_000).unwrap(), DecisionBegin::InProgress(begun.clone()));
        // The same decider asking twice is told the same: it does not run twice either.
        assert_eq!(queue.begin_decision("a", "org-1", &first, 3_000).unwrap(), DecisionBegin::InProgress(begun.clone()));
        assert_eq!(queue.decision_in_progress("a").unwrap(), Some(begun));
        assert_eq!(status(&queue, "a"), "pending", "being decided still reads pending");
    }

    #[test]
    fn a_decision_given_back_leaves_the_approval_pending_for_anyone() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        queued(&queue, "a");
        let (first, second) = (ApprovalDecider::alone().unwrap(), ApprovalDecider::alone().unwrap());
        queue.begin_decision("a", "org-1", &first, 1).unwrap();
        // Another decider cannot give it back for the one that began.
        queue.give_back_decision("a", &second).unwrap();
        assert!(queue.decision_in_progress("a").unwrap().is_some());
        queue.give_back_decision("a", &first).unwrap();
        assert_eq!(queue.decision_in_progress("a").unwrap(), None);
        assert_eq!(queue.begin_decision("a", "org-1", &second, 2).unwrap(), DecisionBegin::Begun);
    }

    #[test]
    fn only_the_decider_that_began_records_and_the_row_goes_with_the_record() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        queued(&queue, "a");
        let (first, second) = (ApprovalDecider::alone().unwrap(), ApprovalDecider::alone().unwrap());
        queue.begin_decision("a", "org-1", &first, 1).unwrap();

        let refused = queue.approve_begun_at("a", "org-1", &reviewer(), None, now_ms(), &second).unwrap_err();
        assert!(refused.to_string().contains("was not begun by this decider"), "{refused}");
        assert_eq!(status(&queue, "a"), "pending");
        assert!(queue.decision_in_progress("a").unwrap().is_some(), "a refused record removes nothing");

        let approved = queue.approve_begun_at("a", "org-1", &reviewer(), Some("ok"), now_ms(), &first).unwrap();
        assert_eq!(approved.status, "approved");
        assert_eq!(queue.decision_in_progress("a").unwrap(), None);
        assert_eq!(queue.begin_decision("a", "org-1", &second, 2).unwrap(), DecisionBegin::NotPending("approved".to_string()));
    }

    #[test]
    fn a_begun_decision_can_be_recorded_as_denied() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        queued(&queue, "a");
        let decider = ApprovalDecider::alone().unwrap();
        queue.begin_decision("a", "org-1", &decider, 1).unwrap();
        assert_eq!(queue.deny_begun_at("a", "org-1", &reviewer(), None, now_ms(), &decider).unwrap().status, "denied");
        assert_eq!(queue.decision_in_progress("a").unwrap(), None);
    }

    /// A denial, an approval or an expiry that did not begin must not
    /// land while a request is being run for the approval.
    #[test]
    fn a_decision_that_did_not_begin_is_refused_while_one_is_in_progress() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        queued(&queue, "a");
        let decider = ApprovalDecider::alone().unwrap();
        queue.begin_decision("a", "org-1", &decider, 1).unwrap();

        for refused in [
            queue.approve("a", "org-1", &reviewer(), None).unwrap_err(),
            queue.deny("a", "org-1", &reviewer(), None).unwrap_err(),
            queue.expire("a", "org-1", "system", None, now_ms().saturating_add(120_000)).unwrap_err(),
        ] {
            assert!(refused.to_string().contains("a decision on approval `a` is in progress"), "{refused}");
        }
        assert_eq!(status(&queue, "a"), "pending");
        let kinds: Vec<String> = queue.audit_events("a").unwrap().into_iter().map(|event| event.event_kind).collect();
        assert_eq!(kinds, ["created"], "a refused decision is not audited as made");

        queue.give_back_decision("a", &decider).unwrap();
        assert_eq!(queue.deny("a", "org-1", &reviewer(), None).unwrap().status, "denied");
    }

    /// A decider that stopped left its row. It is not removed for it:
    /// approving stays refused, and a person's denial closes it with the
    /// reason on the audit record.
    #[test]
    fn an_interrupted_decision_is_closed_only_by_a_denial_that_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let queue = ApprovalQueueRuntime::open(dir.path().join("approvals.sqlite")).unwrap();
        queued(&queue, "a");
        let stopped = ApprovalDecider::open(dir.path()).unwrap();
        let name = stopped.name().to_string();
        queue.begin_decision("a", "org-1", &stopped, 1).unwrap();
        assert!(ApprovalDecider::is_alive(dir.path(), &name));
        drop(stopped);
        assert!(!ApprovalDecider::is_alive(dir.path(), &name));

        let next = ApprovalDecider::open(dir.path()).unwrap();
        assert!(matches!(queue.begin_decision("a", "org-1", &next, 2).unwrap(), DecisionBegin::InProgress(begun) if begun.decider == name));
        assert!(queue.approve("a", "org-1", &reviewer(), None).is_err(), "it is never pending again by itself");

        let wrong = queue.close_interrupted_decision("a", "org-1", &reviewer(), next.name(), now_ms()).unwrap_err();
        assert!(wrong.to_string().contains("was not begun by this decider"), "{wrong}");

        let closed = queue.close_interrupted_decision("a", "org-1", &reviewer(), &name, now_ms()).unwrap();
        assert_eq!(closed.status, "denied");
        assert_eq!(queue.decision_in_progress("a").unwrap(), None);
        let audit = queue.audit_events("a").unwrap();
        let last = audit.last().unwrap();
        assert_eq!(last.event_kind, "denied");
        let reason = last.reason.clone().unwrap_or_default();
        assert!(reason.contains(&name) && reason.contains("its request may have run"), "{reason}");
    }

    /// A store written before decisions were kept in it gains the table
    /// when it is opened, and its approvals are decided as before.
    #[test]
    fn a_store_written_before_gains_the_table_when_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("approvals.sqlite");
        {
            let queue = ApprovalQueueRuntime::open(&path).unwrap();
            queued(&queue, "a");
            queue.conn.lock().unwrap().execute("drop table approval_decisions_in_progress", []).unwrap();
        }
        let queue = ApprovalQueueRuntime::open(&path).unwrap();
        let decider = ApprovalDecider::alone().unwrap();
        assert_eq!(queue.begin_decision("a", "org-1", &decider, 1).unwrap(), DecisionBegin::Begun);
    }
}
