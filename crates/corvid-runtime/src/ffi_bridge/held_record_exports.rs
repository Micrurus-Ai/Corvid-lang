//! What a request held for approval did, kept call by call in a built
//! server, as `corvid serve` keeps it (`crate::held_record`,
//! `docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! A request that may wait for approval runs bound to a first-run record:
//! each call it makes before its `approve` is recorded under a fresh key.
//! When it waits, its held row names that key
//! (`HeldRequestStore::hold_with_record`). When it joins the approval of
//! the same request already waiting, or does not wait at all, the record
//! is dropped when the process ends. Each approved step's run is bound to
//! the held record, so nothing before its last approved step is done
//! again. A run that only checks the held arguments binds none.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::held_record::{fresh_key, HeldRecord};
use crate::held_requests::HeldRequestStore;

/// The key of this request's first-run record, when it has one.
static FIRST_RUN: OnceLock<String> = OnceLock::new();

/// Whether a held row names [`FIRST_RUN`], so it stays.
static HELD: AtomicBool = AtomicBool::new(false);

fn store() -> Arc<HeldRequestStore> {
    let dir = super::approval_wait_exports::data_dir();
    Arc::new(HeldRequestStore::open(&dir).unwrap_or_else(|problem| super::route_runner_exports::stop(format!("the held requests did not open: {problem}"))))
}

/// Bind this run's record, once its route and caller are known: an
/// approved step's run to the held request's record, and the first run of
/// a request a signed-in caller makes to an entry behind `@approval` to a
/// fresh one, as `corvid serve` binds them.
pub(super) fn bind_for_request() {
    let Some(bridge) = super::state::bridge_if_initialized() else { return };
    if let Some((key, granted)) = super::held_run_exports::approved_record() {
        bridge.bind_held_record(Arc::new(HeldRecord::approved_run(store(), key, granted)));
        return;
    }
    if super::held_run_exports::running() {
        return;
    }
    let request = super::route_runner_exports::request();
    if request.caller.is_none() || request.approval_entry().is_none() {
        return;
    }
    let store = store();
    // Records a server that stopped during a request's first run left
    // behind, which no held request names, go once they are old.
    store.sweep_records();
    let key = fresh_key();
    let _ = FIRST_RUN.set(key.clone());
    bridge.bind_held_record(Arc::new(HeldRecord::first_run(store, key)));
}

/// The key this request's first run recorded under, to hold it with.
pub(super) fn first_run_key() -> Option<&'static str> {
    FIRST_RUN.get().map(String::as_str)
}

/// The request was held naming its record, so the record stays.
pub(super) fn held() {
    HELD.store(true, Ordering::Release);
}

/// When the process ends: an approved step's run that was stopped at a
/// call its record does not hold says so to the runner deciding it, which
/// answers the reviewer `409`, as `corvid serve` does; and a first-run
/// record no held request names is dropped.
pub(super) fn at_end() {
    if super::held_run_exports::granted().is_some_and(|granted| granted.work_changed().is_some()) {
        super::held_run_exports::tell_grant();
    }
    drop_unless_held();
}

fn drop_unless_held() {
    let Some(key) = FIRST_RUN.get() else { return };
    if HELD.load(Ordering::Acquire) {
        return;
    }
    let dir = super::approval_wait_exports::data_dir();
    if let Err(problem) = HeldRequestStore::open(&dir).and_then(|store| store.drop_record(key)) {
        eprintln!("corvid: could not drop a request's record: {problem}");
    }
}
