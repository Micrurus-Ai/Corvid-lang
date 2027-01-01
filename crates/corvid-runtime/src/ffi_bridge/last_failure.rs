//! The failure a host's direct call of an exported agent ended with
//! (library failures LF-2c).
//!
//! A host that calls through `corvid_call_agent` reads a failure as the
//! call's status. A host that calls an exported agent's symbol directly gets
//! only the agent's return value, so a failure inside used to stop the
//! program. Now the call returns zero bits, and the host asks
//! [`corvid_last_failure`] whether it failed and why, as C code reads
//! `errno`. Each outermost direct call starts with no failure recorded, so
//! the answer is always about the latest call on this thread.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::outage::{LibraryFailure, LibraryStop};
use crate::catalog::CorvidCallStatus;
use std::cell::RefCell;
use std::ffi::{c_char, CString};

thread_local! {
    static LAST: RefCell<Option<LibraryFailure>> = const { RefCell::new(None) };
}

/// Forget the previous call's failure: a new outermost direct call starts.
pub(crate) fn clear() {
    LAST.with(|last| last.borrow_mut().take());
}

/// Record the failure the direct call on this thread ended with.
pub(crate) fn record(failure: LibraryFailure) {
    LAST.with(|last| *last.borrow_mut() = Some(failure));
}

/// The call status a failure is, as `corvid_call_agent` returns it.
fn status_of(stop: &LibraryStop) -> CorvidCallStatus {
    match stop {
        LibraryStop::ApprovalDenied { .. } => CorvidCallStatus::ApprovalRequired,
        LibraryStop::BudgetExceeded => CorvidCallStatus::BudgetExceeded,
        LibraryStop::Error => CorvidCallStatus::RuntimeError,
    }
}

/// Whether the latest direct call of an exported agent on this thread
/// failed: 1, with its status written to `status` and its message to
/// `message` (release it with `corvid_free_result`), or 0 when it did not.
/// Reading the failure clears it. When a call failed, the value it
/// returned is zero bits and means nothing.
///
/// # Safety
/// `status` and `message` must each be null or point to writable memory.
#[no_mangle]
pub unsafe extern "C" fn corvid_last_failure(status: *mut CorvidCallStatus, message: *mut *mut c_char) -> i32 {
    let Some(failure) = LAST.with(|last| last.borrow_mut().take()) else {
        if !status.is_null() {
            // SAFETY: `status` is non-null here, and the caller promises it points to
            // writable memory.
            unsafe { status.write(CorvidCallStatus::Ok) };
        }
        if !message.is_null() {
            // SAFETY: `message` is non-null here, and the caller promises it points to
            // writable memory.
            unsafe { message.write(std::ptr::null_mut()) };
        }
        return 0;
    };
    if !status.is_null() {
        // SAFETY: `status` is non-null here, and the caller promises it points to
        // writable memory.
        unsafe { status.write(status_of(&failure.stop)) };
    }
    if !message.is_null() {
        let text = failure.message.strip_prefix("corvid: ").unwrap_or(&failure.message).replace('\0', " ");
        let text = CString::new(text).expect("NUL bytes were replaced");
        // SAFETY: `message` is non-null here, and the caller promises it points to
        // writable memory.
        unsafe { message.write(text.into_raw()) };
    }
    1
}
