//! A built program's `atomic:` blocks.
//!
//! The interpreter begins a transaction when a block starts, hands it to
//! each table call the block makes, commits it when the block reaches its
//! end, and rolls it back when the block is left through an error
//! (`Interpreter::eval_atomic`). A built program does the same through
//! these entry points, with the runtime's own `table_begin`,
//! `table_commit` and `table_rollback`, so the database and the trace see
//! the same calls on both tiers.
//!
//! The open transaction is held for the thread that began it. A run's
//! native code stays on one thread from start to end, so a table call, and
//! an agent the block calls, find the block they are in, and two requests
//! a built server runs at once on two threads each have their own. The one
//! thing that moves a run's code to other threads, a `parallel:` block or
//! a fan-out, cannot sit inside an `atomic:` block (the checker refuses
//! it), and an arm that runs a block of its own begins and ends it on its
//! own thread.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::RefCell;
use std::sync::Arc;

use crate::abi::CorvidString;
use crate::tables::{TableEngine, TableTransaction};

thread_local! {
    static OPEN: RefCell<Option<Arc<TableTransaction>>> = const { RefCell::new(None) };
}

/// The transaction of the `atomic:` block this thread is in, if any, for a
/// table call to run in.
pub(super) fn open_transaction() -> Option<Arc<TableTransaction>> {
    OPEN.with(|open| open.borrow().clone())
}

/// The block's transaction, taken from this thread, once no table call
/// still holds it.
fn take_open() -> Option<TableTransaction> {
    let shared = OPEN.with(|open| open.borrow_mut().take())?;
    match Arc::try_unwrap(shared) {
        Ok(transaction) => Some(transaction),
        Err(_) => panic!("internal compiler error: an `atomic:` block's transaction is still in use when it ends"),
    }
}

/// `atomic:` begins: a transaction on `database`, the database the
/// block's tables live in. A block inside another one, which a call from
/// one block into an agent with its own can make, stops the run with the
/// interpreter's sentence; a database that cannot begin is a failed table
/// call, carried as one.
///
/// # Safety
/// `database` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_atomic_begin(database: CorvidString) {
    if super::outage::library_stop_held() {
        return;
    }
    // SAFETY: the caller promises `database` is a live Corvid string.
    let name = unsafe { database.as_str() }.to_string();
    if OPEN.with(|open| open.borrow().is_some()) {
        super::outage::fail("corvid: an `atomic:` block runs inside another one".to_string(), None);
        return;
    }
    let declared = super::table_exports::database_named(&name)
        .unwrap_or_else(|| panic!("internal compiler error: an `atomic:` block names database `{name}`, which no registered table lives in"));
    let call = format!("table:{name}.begin");
    let Some(engine) = TableEngine::from_declaration(&declared.engine, declared.tls.as_deref(), declared.connections) else {
        super::outage::fail(format!("corvid: database `{name}` names engine `{}`, which the runtime does not run", declared.engine), None);
        return;
    };
    let state = super::bridge();
    let runtime = state.corvid_runtime().clone();
    let begun = super::outage::within_deadline(&state.tokio_handle(), async move {
        runtime.table_begin(&declared.name, &declared.location, engine).await
    });
    match begun {
        Ok(transaction) => OPEN.with(|open| *open.borrow_mut() = Some(Arc::new(transaction))),
        Err(err) => {
            super::stop_if_replay_failed(&format!("corvid: `{call}`"), &err);
            super::outage::fail_error(format!("corvid: `{call}`: {err}"), &err, &call);
        }
    }
}

/// `atomic:` reaches its end: its writes commit together. A block whose
/// run was stopped and held, which a library does, is rolled back, as the
/// interpreter rolls back a block that fails.
#[no_mangle]
pub extern "C" fn corvid_atomic_commit() {
    let Some(transaction) = take_open() else { return };
    let state = super::bridge();
    let runtime = state.corvid_runtime().clone();
    if super::outage::library_stop_held() {
        let _ = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.table_rollback(transaction).await });
        return;
    }
    let database = transaction.database().to_string();
    // A commit that has begun ends whole before the request's limit can
    // stop the run (`request_deadline`).
    let committed = super::request_deadline::whole(|| super::outage::within_deadline(&state.tokio_handle(), async move { runtime.table_commit(transaction).await }));
    if let Err(err) = committed {
        let call = format!("table:{database}.commit");
        super::stop_if_replay_failed(&format!("corvid: `{call}`"), &err);
        super::outage::fail_error(format!("corvid: `{call}`: {err}"), &err, &call);
    }
}

/// `atomic:` is left through an error, a `?` that returns from inside it:
/// its writes are undone. A rollback that fails still leaves the database
/// as it was, because the block never committed, so the error that left
/// the block is the one the program goes on with, as on the interpreter.
#[no_mangle]
pub extern "C" fn corvid_atomic_rollback() {
    let Some(transaction) = take_open() else { return };
    let state = super::bridge();
    let runtime = state.corvid_runtime().clone();
    let _ = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.table_rollback(transaction).await });
}

/// A run that ends with a block still open: the code generator commits or
/// rolls back on every way out of a block, so this is its fault and never
/// a state a program reaches. The block is rolled back, so no connection
/// keeps a transaction, and it is said loudly, naming the database.
pub(super) fn roll_back_left_open() {
    let Some(transaction) = take_left_open() else { return };
    let state = super::bridge();
    let runtime = state.corvid_runtime().clone();
    let _ = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.table_rollback(transaction).await });
}

/// The block this thread left open, taken and named on stderr, for the
/// caller to roll back. Shutdown can run while the thread's own values are
/// being destroyed, at exit: an open block went with them, and its
/// connection, never committed, kept nothing, so there is none to take.
pub(super) fn take_left_open() -> Option<TableTransaction> {
    let transaction = OPEN.try_with(|open| open.borrow_mut().take()).ok().flatten()?;
    say!(
        "corvid: internal compiler error: the run ended inside an `atomic:` block on database `{}`; its writes were rolled back",
        transaction.database()
    );
    Arc::try_unwrap(transaction).ok()
}

/// Opens `transaction` as `corvid_atomic_begin` does, for a test.
#[cfg(test)]
pub(super) fn hold_open(transaction: TableTransaction) {
    OPEN.with(|open| *open.borrow_mut() = Some(Arc::new(transaction)));
}
