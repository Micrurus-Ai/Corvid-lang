//! Every SQLite store Corvid keeps is written from many connections at the
//! same moment and refuses none of them. On a built server each request is
//! a process with a connection of its own, and two servers may share one
//! data directory, so this is what a store's writers do under load. Each
//! store is written here through a step that reads before it writes, where
//! it has one: the step SQLite refuses at once unless it took its turn
//! first ([`super::begin`]).
//!
//! (The answers kept for retried calls hold the same in their own tests,
//! from threads and from processes.)

use super::written_at_once_from_many_places;
use std::path::Path;

const PLACES: usize = 8;
const WRITES: usize = 6;

fn nothing_failed(failed: Vec<String>) {
    assert_eq!(failed.len(), 0, "{} of {} writes failed, the first: {:?}", failed.len(), PLACES * WRITES, failed.first());
}

#[test]
fn the_activity_store_adds_every_cost_charged_at_once() {
    use crate::activity::{ActivityRequest, ActivityStore, RequestedBy, RunCost};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("activity.sqlite");
    let first = ActivityStore::open(&path).unwrap();
    let id = first
        .record(&ActivityRequest {
            tenant_id: "public".into(),
            actor_id: "ana".into(),
            action: "move_card".into(),
            requested_by: RequestedBy::Person,
            inputs: serde_json::json!({}),
            requested_ms: 1,
        })
        .unwrap();
    let one_more = RunCost { cost_usd: corvid_decimal::Decimal::ZERO, unknown_cost_calls: 1 };
    nothing_failed(written_at_once_from_many_places(PLACES, WRITES, &path, |path: &Path| ActivityStore::open(path), |store, _, _| store.charge(&id, &one_more)));
    let entry = serde_json::to_value(first.get(&id, "public", "ana").unwrap().unwrap()).unwrap();
    assert_eq!(entry["unknown_cost_calls"].as_u64(), Some((PLACES * WRITES) as u64), "a charge was lost: {entry}");
}

#[test]
fn the_held_requests_store_holds_every_request_held_at_once() {
    use crate::held_requests::HeldRequestStore;
    let dir = tempfile::tempdir().unwrap();
    nothing_failed(written_at_once_from_many_places(PLACES, WRITES, dir.path(), |dir: &Path| HeldRequestStore::open(dir), |store, place, n| {
        store.hold(&format!("approval-{place}-{n}"), "refund", vec![serde_json::json!(n)])
    }));
}

#[test]
fn the_approval_queue_takes_every_request_asked_at_once() {
    use crate::approval_queue::{ApprovalContractRecord, ApprovalCreate, ApprovalQueueRuntime};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("approvals.sqlite");
    let asking = |id: String| ApprovalCreate {
        id: id.clone(),
        tenant_id: "org-1".into(),
        requester_actor_id: "user-1".into(),
        contract: ApprovalContractRecord {
            id: format!("contract-{id}"),
            version: "v1".into(),
            action: "Refund".into(),
            target_kind: "order".into(),
            target_id: "order-1".into(),
            tenant_id: "org-1".into(),
            required_role: "Reviewer".into(),
            max_cost_usd: corvid_decimal::Decimal::parse("0.25").unwrap(),
            data_class: "private".into(),
            irreversible: true,
            expires_ms: crate::tracing::now_ms().saturating_add(60_000),
            replay_key: format!("replay-{id}"),
            created_ms: 0,
        },
        risk_level: "external_side_effect".into(),
        trace_id: format!("trace-{id}"),
    };
    // Asked with the request's identity, the queue first looks for the
    // same request already waiting, then queues this one.
    nothing_failed(written_at_once_from_many_places(PLACES, WRITES, &path, |path: &Path| ApprovalQueueRuntime::open(path), |queue, place, n| {
        queue.create_or_join(asking(format!("approval-{place}-{n}")), &[], Some(&format!("request-{place}-{n}"))).map(|_| ())
    }));
}

#[test]
fn the_durable_queue_counts_every_step_recorded_at_once() {
    use crate::queue::DurableQueueRuntime;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.sqlite");
    let first = DurableQueueRuntime::open(&path).unwrap();
    let job = first.enqueue("send", serde_json::json!({}), 0, 0.0, None, None).unwrap();
    nothing_failed(written_at_once_from_many_places(PLACES, WRITES, &path, |path: &Path| DurableQueueRuntime::open(path), |queue, _, _| {
        queue.record_loop_usage(&job.id, 1, 0, 0.0, 0, "worker").map(|_| ())
    }));
    let counted = first.record_loop_usage(&job.id, 0, 0, 0.0, 0, "worker").unwrap();
    assert_eq!(counted.usage.steps, (PLACES * WRITES) as u64, "a step was lost");
}

#[test]
fn the_sign_in_store_keeps_every_session_made_at_once() {
    use crate::auth::{AuthActor, SessionAuthRuntime, SessionCreate};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("auth.sqlite");
    SessionAuthRuntime::open(&path)
        .unwrap()
        .upsert_actor(AuthActor {
            id: "ana".into(),
            tenant_id: "public".into(),
            display_name: "Ana".into(),
            actor_kind: "user".into(),
            auth_method: "session".into(),
            assurance_level: "aal1".into(),
            role_fingerprint: "sha256:roles".into(),
            permission_fingerprint: "sha256:permissions".into(),
            created_ms: 1,
            updated_ms: 1,
        })
        .unwrap();
    nothing_failed(written_at_once_from_many_places(PLACES, WRITES, &path, |path: &Path| SessionAuthRuntime::open(path), |store, place, n| {
        store
            .create_session(SessionCreate {
                id: format!("session-{place}-{n}"),
                actor_id: "ana".into(),
                tenant_id: "public".into(),
                raw_token: format!("token-{place}-{n}"),
                issued_ms: 1,
                expires_ms: 1000,
                csrf_binding_id: "binding".into(),
            })
            .map(|_| ())
    }));
}

#[test]
fn the_approved_results_store_keeps_every_answer_kept_at_once() {
    use crate::approved_results::ApprovedResults;
    let dir = tempfile::tempdir().unwrap();
    nothing_failed(written_at_once_from_many_places(PLACES, WRITES, dir.path(), |dir: &Path| ApprovedResults::open(dir), |store, place, n| {
        store.keep(&format!("approval-{place}-{n}"), "refund", &serde_json::json!(n), u64::MAX / 4)
    }));
}
