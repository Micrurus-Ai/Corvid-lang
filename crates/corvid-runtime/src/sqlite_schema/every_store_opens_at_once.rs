//! Every SQLite store Corvid keeps opens when many processes open it at the
//! same moment, whether it is new or was written by an earlier release that
//! lacked its newer columns. On a built server each request is a process of
//! its own, so this is what the first requests after a start or an upgrade
//! do. (The held-requests store, whose opener is private to it, holds the
//! same in its own tests.)

use super::{as_before, opened_at_once_from_many_places};
use std::path::Path;

fn approval_queue(path: &Path) -> Result<(), crate::errors::RuntimeError> {
    crate::approval_queue::ApprovalQueueRuntime::open(path).map(|_| ())
}

fn activity(path: &Path) -> Result<(), crate::errors::RuntimeError> {
    crate::activity::ActivityStore::open(path).map(|_| ())
}

fn kept_tokens(path: &Path) -> Result<(), crate::errors::RuntimeError> {
    let key = corvid_crypto::DataKey::from_base64(&format!("{}=", "A".repeat(43))).unwrap();
    let keyring = corvid_crypto::Keyring::new(std::sync::Arc::new(key), None);
    crate::caller_tokens::KeptTokenStore::open(path, keyring).map(|_| ())
}

fn durable_queue(path: &Path) -> Result<(), crate::errors::RuntimeError> {
    crate::queue::DurableQueueRuntime::open(path).map(|_| ())
}

fn kept_values(path: &Path) -> Result<(), crate::errors::RuntimeError> {
    crate::store::SqliteStoreBackend::open(path).map(|_| ())
}

#[test]
fn the_approval_queue_opens_at_once_in_every_place() {
    let earlier = |path: &Path| {
        as_before(
            path,
            approval_queue,
            &[],
            &[("approval_contracts", "max_cost"), ("approval_queue", "max_cost")],
        )
    };
    assert_eq!(opened_at_once_from_many_places(earlier, approval_queue), Vec::<String>::new());
}

#[test]
fn the_activity_store_opens_at_once_in_every_place() {
    let earlier = |path: &Path| {
        as_before(
            path,
            activity,
            &[],
            &[
                ("action_activity", "changes"),
                ("action_activity", "cost"),
                ("action_activity", "assistant_said"),
            ],
        )
    };
    assert_eq!(opened_at_once_from_many_places(earlier, activity), Vec::<String>::new());
}

#[test]
fn the_kept_token_store_opens_at_once_in_every_place() {
    let earlier = |path: &Path| as_before(path, kept_tokens, &[], &[("kept_tokens", "refresh_sealed")]);
    assert_eq!(opened_at_once_from_many_places(earlier, kept_tokens), Vec::<String>::new());
}

#[test]
fn the_durable_queue_opens_at_once_in_every_place() {
    let earlier = |path: &Path| {
        let mut columns: Vec<(&str, &str)> = [
            "input_schema",
            "idempotency_key",
            "output_kind",
            "output_fingerprint",
            "failure_kind",
            "failure_fingerprint",
            "next_run_ms",
            "lease_owner",
            "lease_expires_ms",
            "approval_id",
            "approval_expires_ms",
            "approval_reason",
        ]
        .into_iter()
        .map(|column| ("queue_jobs", column))
        .collect();
        columns.push(("queue_schedules", "max_missed"));
        as_before(path, durable_queue, &["queue_jobs_idempotency_key"], &columns)
    };
    assert_eq!(opened_at_once_from_many_places(earlier, durable_queue), Vec::<String>::new());
}

#[test]
fn the_kept_value_store_opens_at_once_in_every_place() {
    let earlier = |path: &Path| {
        as_before(
            path,
            kept_values,
            &[],
            &[("corvid_store", "provenance_json"), ("corvid_store", "revision")],
        )
    };
    assert_eq!(opened_at_once_from_many_places(earlier, kept_values), Vec::<String>::new());
}

fn sign_ins(path: &Path) -> Result<(), crate::errors::RuntimeError> {
    crate::auth::SessionAuthRuntime::open(path).map(|_| ())
}

/// The sign-in store has gained no column since it was first made, so the
/// store an earlier release left is the one this release makes.
#[test]
fn the_sign_in_store_opens_at_once_in_every_place() {
    let earlier = |path: &Path| sign_ins(path).unwrap();
    assert_eq!(opened_at_once_from_many_places(earlier, sign_ins), Vec::<String>::new());
}
