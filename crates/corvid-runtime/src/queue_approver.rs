//! `QueueApprover` — the approver `corvid serve` constructs when an
//! approval-gated route is hit and no interactive approver is available.
//!
//! `corvid serve` (slice `35V2-P42-E0-serve-2`) constructs an
//! interpreter `Runtime` for each request, but the runtime expects an
//! `Approver` to decide every `approve` boundary synchronously.
//! Slice `35V2-P42-E0-serve-4` shipped a `ProgrammaticApprover::
//! always_no()` so dangerous writes deny-by-default and the route
//! answers `403 approval_required`. That stance was safe but
//! developer-unusable — every approval-gated request died at the gate.
//!
//! This module implements the **async-approval** model the slice spec
//! at `ROADMAP.md` line ~2848 calls for: when an `approve` boundary
//! fires, `QueueApprover` creates a pending entry in the existing
//! `ApprovalQueueRuntime` flow (the same store the runtime / catalog
//! ABI / audit-log surfaces already use) and surfaces the queued state
//! to the HTTP layer via the new `RuntimeError::ApprovalQueued`
//! variant. `serve_cmd::finish` then answers `202 Accepted` with the
//! approval id so the client can poll `GET /__approvals/<id>` for the
//! eventual decision.
//!
//! **Why `RuntimeError::ApprovalQueued` rather than a third
//! `ApprovalDecision` variant.** The `Approver::approve` contract
//! returns `Result<ApprovalDecision, RuntimeError>` where the `Ok`
//! arm covers `Approve` / `Deny` — both *synchronous* decisions the
//! agent uses to either proceed or fail-fast. A queued approval is
//! neither: the agent must NOT proceed (no decision yet), but it
//! also has not been denied. Modelling the suspend as an error
//! variant keeps the trait shape stable for every existing impl
//! (`StdinApprover`, `ProgrammaticApprover`, the future browser
//! dialog approver) — none of those ever produce `ApprovalQueued`,
//! so they need no change. The runtime's existing fast-fail-on-error
//! plumbing carries the queued state up to the request boundary
//! where `serve_cmd::finish` differentiates it from
//! `ApprovalDenied`.
//!
//! **Identity and policy are both explicit.** The verified route actor
//! supplies `requested_by` and `tenant_id`; the compiled route supplies
//! reviewer role, risk, data class, expiry, cost ceiling, and
//! reversibility. There is no process-global tenant, anonymous
//! requester, fabricated reviewer role, or serve-owned policy default.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::approval_queue::{
    ApprovalContractRecord, ApprovalCreate, ApprovalQueueRuntime,
};
use crate::approvals::{ApprovalDecision, ApprovalRequest, Approver};
use crate::RuntimeError;
use futures::future::BoxFuture;
use futures::FutureExt;

/// Verified identity attached to approvals created during one served
/// request. Both values are mandatory, so the queue cannot substitute
/// a process-global tenant or anonymous requester.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequester {
    pub actor_id: String,
    pub tenant_id: String,
}

/// Compiled policy of the route currently executing. All fields come
/// from its mandatory `@approval(...)` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalQueuePolicy {
    pub route: String,
    pub required_role: String,
    pub risk_level: String,
    pub data_class: String,
    pub expires_in_ms: u64,
    /// Exact (exact money XM-3b).
    pub max_cost_usd: corvid_decimal::Decimal,
    pub irreversible: bool,
}
/// Approver that turns every `approve` boundary into a pending queue
/// entry and surfaces the queued state as a `RuntimeError::
/// ApprovalQueued`. The wrapped `ApprovalQueueRuntime` is the same
/// store the rest of the runtime uses, so admin endpoints below can
/// list / get / transition queue entries through its API surface.
pub struct QueueApprover {
    queue: Arc<ApprovalQueueRuntime>,
    requester: ApprovalRequester,
    policy: ApprovalQueuePolicy,
    /// Per-process monotonic counter, combined with the nanosecond
    /// wall clock to produce an approval id that's unique across
    /// every call in this serve process (a wall-clock collision
    /// inside the same nanosecond is bounded above by `AtomicU64`'s
    /// monotonic step).
    next: AtomicU64,
    /// The request this run holds, as the server names it: the same
    /// request asked again while its approval waits joins that approval.
    request: Option<String>,
}

/// The request an approval holds, as one text: the route or action
/// `label`, the `person` who sent it, and its `input`, each argument as
/// the server writes it, an upload as its recording form
/// (`crate::kept_uploads::recording_form`), never its bytes. Two requests
/// are the same request exactly when these texts are equal, so the same
/// request asked again while its approval waits joins that approval
/// ([`QueueApprover::for_request`]).
///
/// The text is stored with each approval and compared with what later
/// requests make, so it never changes: a request sent after an upgrade
/// still joins one that an earlier release queued.
pub fn request_identity(label: &str, person: &str, input: &[serde_json::Value]) -> String {
    serde_json::json!({ "call": label, "person": person, "input": input }).to_string()
}

impl QueueApprover {
    pub fn new(
        queue: Arc<ApprovalQueueRuntime>,
        requester: ApprovalRequester,
        policy: ApprovalQueuePolicy,
    ) -> Self {
        Self {
            queue,
            requester,
            policy,
            next: AtomicU64::new(0),
            request: None,
        }
    }

    /// This approver, for a run that holds `request`: the action or
    /// route, the input as sent and the person, as one text.
    pub fn for_request(mut self, request: String) -> Self {
        self.request = Some(request);
        self
    }

    /// Before the run starts: if the request this approver is for already
    /// waits for approval, join it as this requester asking again, and
    /// return the `ApprovalQueued` its run would have stopped with, so the
    /// server answers it without running anything. `None` when it does not
    /// wait, or when this approver names no request. The identity is the
    /// one the `approve` joins by: it names the request, never the
    /// approval's label, so it is the same text before the run as at any
    /// of its steps.
    pub fn join_waiting(&self) -> Option<RuntimeError> {
        let request = self.request.as_deref()?;
        let trace_id = format!("serve-trace-{}", self.mint_approval_id());
        match self.queue.join_waiting(&self.requester.tenant_id, &self.requester.actor_id, request, &trace_id) {
            Ok(Some(record)) => Some(RuntimeError::ApprovalQueued { approval_id: record.id }),
            Ok(None) => None,
            Err(e) => Some(RuntimeError::ApprovalFailed(format!("approval queue join failed: {e}"))),
        }
    }

    /// The queue, the requester and the request this approver is for, to
    /// reserve the request's run (`crate::request_run`); `None` when it
    /// names no request.
    pub(crate) fn for_run(&self) -> Option<(&Arc<ApprovalQueueRuntime>, &ApprovalRequester, &str, String)> {
        let request = self.request.as_deref()?;
        Some((&self.queue, &self.requester, request, format!("serve-trace-{}", self.mint_approval_id())))
    }

    fn mint_approval_id(&self) -> String {
        let now_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let seq = self.next.fetch_add(1, Ordering::Relaxed);
        format!("serve-{now_ns}-{seq}")
    }
}

impl Approver for QueueApprover {
    fn approve<'a>(
        &'a self,
        req: &'a ApprovalRequest,
    ) -> BoxFuture<'a, Result<ApprovalDecision, RuntimeError>> {
        self.approve_by(req, None)
    }

    /// Queue the step for the reviewers of `role`, the one its `approve`
    /// names with `by`, or of the policy's role when it names none.
    fn approve_by<'a>(
        &'a self,
        req: &'a ApprovalRequest,
        role: Option<&'a str>,
    ) -> BoxFuture<'a, Result<ApprovalDecision, RuntimeError>> {
        async move {
            let required_role = role.map(str::to_string).unwrap_or_else(|| self.policy.required_role.clone());
            let approval_id = self.mint_approval_id();
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let label = &req.label;
            let create = ApprovalCreate {
                id: approval_id.clone(),
                tenant_id: self.requester.tenant_id.clone(),
                requester_actor_id: self.requester.actor_id.clone(),
                contract: ApprovalContractRecord {
                    id: format!("serve:{label}"),
                    version: "v1".to_string(),
                    action: label.clone(),
                    target_kind: "http_route".to_string(),
                    target_id: self.policy.route.clone(),
                    tenant_id: self.requester.tenant_id.clone(),
                    required_role,
                    max_cost_usd: self.policy.max_cost_usd,
                    data_class: self.policy.data_class.clone(),
                    irreversible: self.policy.irreversible,
                    expires_ms: now_ms.saturating_add(self.policy.expires_in_ms),
                    replay_key: format!("serve-replay-{approval_id}"),
                    created_ms: 0,
                },
                risk_level: self.policy.risk_level.clone(),
                trace_id: format!("serve-trace-{approval_id}"),
            };
            match self.queue.create_or_join(create, &req.args, self.request.as_deref()) {
                Ok((record, _joined)) => Err(RuntimeError::ApprovalQueued { approval_id: record.id }),
                Err(e) => Err(RuntimeError::ApprovalFailed(format!(
                    "approval queue create failed: {e}"
                ))),
            }
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text approvals already stored were written with: a request sent
    /// after an upgrade must still join one an earlier release queued.
    #[test]
    fn a_requests_identity_is_the_text_earlier_releases_stored() {
        let input = [serde_json::json!({ "id": 7, "note": "charged twice" }), serde_json::json!("hana")];
        assert_eq!(
            request_identity("POST /payouts", "hana", &input),
            r#"{"call":"POST /payouts","input":[{"id":7,"note":"charged twice"},"hana"],"person":"hana"}"#
        );
    }

    fn fresh_queue() -> Arc<ApprovalQueueRuntime> {
        Arc::new(
            ApprovalQueueRuntime::open_in_memory().expect("open in-memory approval queue"),
        )
    }

    fn policy() -> ApprovalQueuePolicy {
        ApprovalQueuePolicy {
            route: "POST /messages".into(),
            required_role: "reviewer".into(),
            risk_level: "high".into(),
            data_class: "customer_message".into(),
            expires_in_ms: 60_000,
            max_cost_usd: corvid_decimal::Decimal::parse("2.5").unwrap(),
            irreversible: true,
        }
    }

    /// `approve FinanceSignOff(id) by "finance"`: the step is queued for
    /// the reviewers of the role it names, not the policy's.
    #[tokio::test]
    async fn a_step_that_names_its_role_is_queued_for_that_role() {
        let queue = fresh_queue();
        let approver = QueueApprover::new(
            queue.clone(),
            ApprovalRequester { actor_id: "requester-7".into(), tenant_id: "tenant-blue".into() },
            policy(),
        );
        let req = ApprovalRequest { label: "FinanceSignOff".to_string(), args: vec![] };
        let Err(RuntimeError::ApprovalQueued { approval_id }) = approver.approve_by(&req, Some("finance")).await else {
            panic!("the step is queued");
        };
        assert_eq!(queue.get(&approval_id).unwrap().unwrap().required_role, "finance");
    }

    #[tokio::test]
    async fn queue_approver_creates_pending_entry_and_returns_approval_queued() {
        let queue = fresh_queue();
        let approver = QueueApprover::new(
            queue.clone(),
            ApprovalRequester {
                actor_id: "requester-7".into(),
                tenant_id: "tenant-blue".into(),
            },
            policy(),
        );

        let req = ApprovalRequest {
            label: "SendExecutiveFollowUp".to_string(),
            args: vec![],
        };
        let outcome = approver.approve(&req).await;

        match outcome {
            Err(RuntimeError::ApprovalQueued { approval_id }) => {
                let record = queue
                    .get(&approval_id)
                    .expect("queue get must not error")
                    .expect("queue must contain the freshly created approval");
                assert_eq!(record.id, approval_id);
                assert_eq!(record.tenant_id, "tenant-blue");
                assert_eq!(record.requester_actor_id, "requester-7");
                assert_eq!(record.action, "SendExecutiveFollowUp");
                assert_eq!(record.status, "pending");
                assert_eq!(record.required_role, "reviewer");
                assert_eq!(record.risk_level, "high");
                assert_eq!(record.data_class, "customer_message");
                assert_eq!(record.max_cost_usd, corvid_decimal::Decimal::parse("2.5").unwrap());
                assert!(record.irreversible);
                assert_eq!(record.target_id, "POST /messages");
                let lifetime_ms = record.expires_ms.saturating_sub(record.created_ms);
                assert!(
                    (59_900..=60_000).contains(&lifetime_ms),
                    "the compiled 60s policy must survive queue insertion latency: {lifetime_ms}ms"
                );
            }
            other => panic!(
                "expected RuntimeError::ApprovalQueued, got {other:?} — the queue approver \
                 must NEVER return Approve / Deny synchronously (that's the StdinApprover / \
                 ProgrammaticApprover contract); a queued approval has no decision yet."
            ),
        }
    }

    #[tokio::test]
    async fn queue_approver_mints_distinct_ids_under_burst() {
        // Same-process burst — the AtomicU64 sequence step guarantees
        // distinct ids even if the nanosecond wall clock collides
        // (which on Windows it can — system clock granularity is
        // ~15ms historically).
        let queue = fresh_queue();
        let approver = QueueApprover::new(
            queue.clone(),
            ApprovalRequester {
                actor_id: "requester-7".into(),
                tenant_id: "tenant-blue".into(),
            },
            policy(),
        );

        let mut ids = std::collections::HashSet::new();
        for _ in 0..50 {
            let req = ApprovalRequest {
                label: "Burst".to_string(),
                args: vec![],
            };
            match approver.approve(&req).await {
                Err(RuntimeError::ApprovalQueued { approval_id }) => {
                    assert!(
                        ids.insert(approval_id.clone()),
                        "duplicate approval id `{approval_id}` — the per-process \
                         AtomicU64 step is meant to make collisions impossible"
                    );
                }
                other => panic!("expected ApprovalQueued, got {other:?}"),
            }
        }
        assert_eq!(ids.len(), 50);
    }

    /// Before its run, a request finds the approval of the same request
    /// that waits, and joins it as asking again; a different input, a
    /// different person or another tenant is not joined, and nothing
    /// changes.
    #[tokio::test]
    async fn a_request_joins_the_same_request_that_waits_before_it_runs() {
        let queue = fresh_queue();
        let approver_for = |person: &str, tenant: &str, input: serde_json::Value| {
            QueueApprover::new(
                queue.clone(),
                ApprovalRequester { actor_id: person.into(), tenant_id: tenant.into() },
                policy(),
            )
            .for_request(request_identity("POST /messages", person, &[input]))
        };
        let first = approver_for("hana", "tenant-blue", serde_json::json!({ "id": 7 }));
        assert!(first.join_waiting().is_none(), "nothing waits yet");
        let req = ApprovalRequest { label: "Send".to_string(), args: vec![] };
        let Err(RuntimeError::ApprovalQueued { approval_id }) = first.approve(&req).await else { panic!("queued") };

        let again = approver_for("hana", "tenant-blue", serde_json::json!({ "id": 7 }));
        match again.join_waiting() {
            Some(RuntimeError::ApprovalQueued { approval_id: joined }) => assert_eq!(joined, approval_id),
            other => panic!("the same request joins the one that waits: {other:?}"),
        }
        assert_eq!(queue.asked_again(&approval_id).unwrap(), 1);

        assert!(approver_for("hana", "tenant-blue", serde_json::json!({ "id": 8 })).join_waiting().is_none());
        assert!(approver_for("mo", "tenant-blue", serde_json::json!({ "id": 7 })).join_waiting().is_none());
        assert!(approver_for("hana", "tenant-green", serde_json::json!({ "id": 7 })).join_waiting().is_none());
        assert!(QueueApprover::new(queue.clone(), ApprovalRequester { actor_id: "hana".into(), tenant_id: "tenant-blue".into() }, policy()).join_waiting().is_none(), "no request named, nothing to join");
        assert_eq!(queue.asked_again(&approval_id).unwrap(), 1, "a request that did not join changes nothing");
    }
}
