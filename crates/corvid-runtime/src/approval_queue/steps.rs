//! The steps of one request that reaches more than one `approve`
//! (`docs/proposals/several-approvals-in-one-request.md`).
//!
//! Each `approve` a request reaches is an approval of its own, shown to a
//! reviewer in turn. An approval queued for a request's next step
//! *follows* the one before it: one row here per later step. What was
//! approved at each step is the queue's own record of it, so a server
//! approving a later step reads the earlier ones from here and nothing
//! the held request carries can widen them.
//!
//! A table of its own: a queue written by an earlier release reads as
//! before, its approvals with no steps.

use super::{sqlite_error, ApprovalContractRecord, ApprovalCreate, ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::errors::RuntimeError;
use rusqlite::{params, OptionalExtension};

pub(super) const TABLE: &str = "create table if not exists approval_steps (
    approval_id text primary key,
    follows_id text not null,
    tenant_id text not null
);
create index if not exists approval_steps_follows on approval_steps(follows_id);";

/// Link `next` to the approval it follows, and move the request's
/// identity to it, so the same request asked again while the next step
/// waits joins that step. Called in the transaction that queues `next`.
pub(super) fn link_tx(tx: &rusqlite::Transaction<'_>, next: &str, follows: &str, tenant_id: &str) -> Result<(), RuntimeError> {
    tx.execute("insert into approval_steps (approval_id, follows_id, tenant_id) values (?1, ?2, ?3)", params![next, follows, tenant_id])
        .map_err(sqlite_error)?;
    tx.execute("update approval_requests set approval_id = ?1 where approval_id = ?2", params![next, follows]).map_err(sqlite_error)?;
    Ok(())
}

impl ApprovalQueueRuntime {
    /// Queue `label(arguments)` as `id`, the step of `record`'s request
    /// after `record`: the same requester, tenant and policy (role, risk,
    /// data, cost limit, whether it can be undone), and the same time to
    /// wait for a decision, counted from now. Queued and linked in one
    /// transaction, so a step never waits without the one it follows.
    pub fn queue_next_step(
        &self,
        record: &ApprovalQueueRecord,
        id: &str,
        label: &str,
        arguments: &[serde_json::Value],
    ) -> Result<ApprovalQueueRecord, RuntimeError> {
        self.queue_next_step_as(record, id, label, arguments, None)
    }

    /// [`Self::queue_next_step`], for the reviewers of `role` when it is
    /// given: the role the step's `approve` names with `by`, or its entry
    /// point's. `None` keeps `record`'s role.
    pub fn queue_next_step_as(
        &self,
        record: &ApprovalQueueRecord,
        id: &str,
        label: &str,
        arguments: &[serde_json::Value],
        role: Option<&str>,
    ) -> Result<ApprovalQueueRecord, RuntimeError> {
        let waits_for = record.expires_ms.saturating_sub(record.created_ms);
        let input = ApprovalCreate {
            id: id.to_string(),
            tenant_id: record.tenant_id.clone(),
            requester_actor_id: record.requester_actor_id.clone(),
            contract: ApprovalContractRecord {
                id: format!("serve:{label}"),
                version: record.contract_version.clone(),
                action: label.to_string(),
                target_kind: record.target_kind.clone(),
                target_id: record.target_id.clone(),
                tenant_id: record.tenant_id.clone(),
                required_role: role.map(str::to_string).unwrap_or_else(|| record.required_role.clone()),
                max_cost_usd: record.max_cost_usd,
                data_class: record.data_class.clone(),
                irreversible: record.irreversible,
                expires_ms: crate::tracing::now_ms().saturating_add(waits_for),
                replay_key: format!("serve-replay-{id}"),
                created_ms: 0,
            },
            risk_level: record.risk_level.clone(),
            trace_id: format!("serve-trace-{id}"),
        };
        self.create_following(input, arguments, &record.id)
    }

    /// The approval `id` follows, when it is a later step of a request.
    pub fn follows(&self, id: &str) -> Result<Option<String>, RuntimeError> {
        self.conn
            .lock()
            .unwrap()
            .query_row("select follows_id from approval_steps where approval_id = ?1", params![id], |row| row.get(0))
            .optional()
            .map_err(sqlite_error)
    }

    /// The approval that follows `id`, when its request reached another
    /// `approve` after it.
    pub fn followed_by(&self, id: &str) -> Result<Option<String>, RuntimeError> {
        self.conn
            .lock()
            .unwrap()
            .query_row("select approval_id from approval_steps where follows_id = ?1", params![id], |row| row.get(0))
            .optional()
            .map_err(sqlite_error)
    }

    /// Every step of the request `id` is a step of, first to last, `id`
    /// among them. One record for an approval with no steps.
    pub fn steps_of(&self, id: &str) -> Result<Vec<ApprovalQueueRecord>, RuntimeError> {
        let missing = |id: &str| RuntimeError::Other(format!("approval `{id}` not found"));
        let mut first = id.to_string();
        // A step follows only one, written once when it is queued, so the
        // walk ends; the bound keeps a store edited by hand from looping.
        for _ in 0..10_000 {
            match self.follows(&first)? {
                Some(earlier) => first = earlier,
                None => break,
            }
        }
        let mut steps = vec![self.get(&first)?.ok_or_else(|| missing(&first))?];
        while let Some(next) = self.followed_by(&steps[steps.len() - 1].id)? {
            if steps.len() >= 10_000 || steps.iter().any(|step| step.id == next) {
                break;
            }
            steps.push(self.get(&next)?.ok_or_else(|| missing(&next))?);
        }
        Ok(steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval_authorization::ApprovalActorContext;

    fn first_step(queue: &ApprovalQueueRuntime) -> ApprovalQueueRecord {
        let now = crate::tracing::now_ms();
        let input = ApprovalCreate {
            id: "apr-1".into(),
            tenant_id: "org-1".into(),
            requester_actor_id: "hana".into(),
            contract: ApprovalContractRecord {
                id: "serve:First".into(),
                version: "v1".into(),
                action: "First".into(),
                target_kind: "http_route".into(),
                target_id: "POST /two".into(),
                tenant_id: "org-1".into(),
                required_role: "manager".into(),
                max_cost_usd: corvid_decimal::Decimal::parse("2.5").unwrap(),
                data_class: "ticket".into(),
                irreversible: true,
                expires_ms: now + 60_000,
                replay_key: "serve-replay-apr-1".into(),
                created_ms: 0,
            },
            risk_level: "refund".into(),
            trace_id: "serve-trace-apr-1".into(),
        };
        queue.create_or_join(input, &[serde_json::json!(4)], Some("POST /two {\"id\":4} hana")).unwrap().0
    }

    #[test]
    fn a_next_step_follows_its_request_with_the_same_policy_and_takes_its_request() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        let first = first_step(&queue);
        let next = queue.queue_next_step(&first, "apr-1-step-2", "Second", &[serde_json::json!(4)]).unwrap();
        assert_eq!((next.action.as_str(), next.status.as_str(), next.requester_actor_id.as_str()), ("Second", "pending", "hana"));
        assert_eq!((next.required_role.as_str(), next.risk_level.as_str(), next.data_class.as_str(), next.irreversible), ("manager", "refund", "ticket", true));
        assert_eq!(next.max_cost_usd, first.max_cost_usd);
        assert_eq!(next.target_id, "POST /two");
        let waits = next.expires_ms.saturating_sub(next.created_ms);
        assert!((59_000..=60_000).contains(&waits), "{waits}");
        assert_eq!(queue.arguments("org-1", "apr-1-step-2").unwrap(), vec![serde_json::json!(4)]);
        assert_eq!(queue.follows("apr-1-step-2").unwrap().as_deref(), Some("apr-1"));
        assert_eq!(queue.followed_by("apr-1").unwrap().as_deref(), Some("apr-1-step-2"));
        assert_eq!(queue.follows("apr-1").unwrap(), None);
        let ids = |id: &str| queue.steps_of(id).unwrap().into_iter().map(|step| step.id).collect::<Vec<_>>();
        assert_eq!(ids("apr-1"), ["apr-1", "apr-1-step-2"]);
        assert_eq!(ids("apr-1-step-2"), ["apr-1", "apr-1-step-2"]);

        // The same request asked again while the next step waits joins it.
        let again = ApprovalCreate { id: "apr-9".into(), ..create_like(&first) };
        let (joined, was_joined) = queue.create_or_join(again, &[serde_json::json!(4)], Some("POST /two {\"id\":4} hana")).unwrap();
        assert!(was_joined);
        assert_eq!(joined.id, "apr-1-step-2");

        // The requester still never decides a step of their own.
        let requester = ApprovalActorContext { actor_id: "hana".into(), tenant_id: "org-1".into(), role: "manager".into() };
        assert!(queue.approve("apr-1-step-2", "org-1", &requester, None).is_err());
    }

    #[test]
    fn an_approval_with_no_steps_is_its_own_request() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        let first = first_step(&queue);
        assert_eq!(queue.steps_of(&first.id).unwrap().len(), 1);
        assert_eq!(queue.followed_by(&first.id).unwrap(), None);
    }

    fn create_like(record: &ApprovalQueueRecord) -> ApprovalCreate {
        ApprovalCreate {
            id: record.id.clone(),
            tenant_id: record.tenant_id.clone(),
            requester_actor_id: record.requester_actor_id.clone(),
            contract: ApprovalContractRecord {
                id: "serve:First".into(),
                version: "v1".into(),
                action: "First".into(),
                target_kind: record.target_kind.clone(),
                target_id: record.target_id.clone(),
                tenant_id: record.tenant_id.clone(),
                required_role: record.required_role.clone(),
                max_cost_usd: record.max_cost_usd,
                data_class: record.data_class.clone(),
                irreversible: record.irreversible,
                expires_ms: record.expires_ms,
                replay_key: "serve-replay-again".into(),
                created_ms: 0,
            },
            risk_level: record.risk_level.clone(),
            trace_id: "serve-trace-again".into(),
        }
    }
}
