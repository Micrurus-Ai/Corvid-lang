//! One call at a time into a library (library failures LF-0).
//!
//! The native heap is single-threaded: reference counts are plain integers
//! and the collector's tracking lists are global (`runtime/alloc.c`). A
//! binary runs on its one native thread, but a host may call a library
//! from many threads at once. Every library entry point therefore holds
//! this lock for its call: each exported agent's wrapper through
//! [`corvid_library_enter`] and [`corvid_library_leave`], and the catalog's
//! C API through [`LibraryCall`]. It is re-entrant, because something the
//! library calls (a tool a host registered from C) may call back into the
//! library on the same thread. See
//! `docs/proposals/library-failures-return.md`.

use std::sync::{Condvar, Mutex};
use std::thread::ThreadId;

struct Holder {
    thread: Option<ThreadId>,
    depth: usize,
}

static HOLDER: Mutex<Holder> = Mutex::new(Holder { thread: None, depth: 0 });
static FREED: Condvar = Condvar::new();

fn holder() -> std::sync::MutexGuard<'static, Holder> {
    HOLDER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Wait until no other thread is inside the library, then enter it.
pub(crate) fn enter() {
    let me = std::thread::current().id();
    let mut held = holder();
    while held.thread.is_some_and(|thread| thread != me) {
        held = FREED.wait(held).unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    held.thread = Some(me);
    held.depth += 1;
}

/// Leave the library; the last leave on this thread lets another in.
pub(crate) fn leave() {
    let me = std::thread::current().id();
    let mut held = holder();
    if held.thread != Some(me) || held.depth == 0 {
        // A leave without its enter is a compiler bug; continuing would
        // let two threads into the heap.
        eprintln!("corvid: internal error: a library call left without entering");
        std::process::abort();
    }
    held.depth -= 1;
    if held.depth == 0 {
        held.thread = None;
        FREED.notify_one();
    }
}

thread_local! {
    /// How many catalog calls this thread is inside. A failure inside one
    /// is held and returned to the host as the call's status (LF-1).
    static CATALOG_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many exported agents' wrappers this thread is inside, whether a
    /// catalog call or the host called them. A failure inside a direct call
    /// is held too, and the host reads it with `corvid_last_failure` (LF-2c).
    static WRAPPER_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether this thread is inside a call a library's host made, through the
/// catalog's C API or an exported symbol, which returns a failure to the
/// host instead of stopping.
pub(crate) fn in_catalog_call() -> bool {
    CATALOG_CALLS.with(|calls| calls.get() > 0) || WRAPPER_CALLS.with(|calls| calls.get() > 0)
}

/// Whether a stop in pure code is held for compiled code to unwind, not
/// the end of the program: inside a call a library's host made, which
/// returns it as the call's status, or while a row `show_each` draws is
/// drawn, whose function gives the mark in the row's place.
pub(crate) fn holds_stops() -> bool {
    in_catalog_call() || super::row_scope::in_row_scope()
}

/// Whether this thread is inside a call made through the catalog's C API,
/// whose invoker takes a held failure as the call's status.
pub(crate) fn in_catalog_api_call() -> bool {
    CATALOG_CALLS.with(|calls| calls.get() > 0)
}

/// Whether the wrapper running now is the outermost one a host called
/// directly, which hands a held failure to `corvid_last_failure`.
pub(crate) fn in_outermost_direct_call() -> bool {
    !in_catalog_api_call() && WRAPPER_CALLS.with(|calls| calls.get() == 1)
}

/// Holds the library for a call made through the catalog's C API.
pub(crate) struct LibraryCall(());

impl LibraryCall {
    pub(crate) fn enter() -> Self {
        enter();
        CATALOG_CALLS.with(|calls| calls.set(calls.get() + 1));
        Self(())
    }
}

impl Drop for LibraryCall {
    fn drop(&mut self) {
        CATALOG_CALLS.with(|calls| calls.set(calls.get() - 1));
        leave();
    }
}

/// Called first by each exported agent's wrapper. An outermost call the
/// host made directly starts with no failure recorded (LF-2c).
#[no_mangle]
pub extern "C" fn corvid_library_enter() {
    enter();
    let depth = WRAPPER_CALLS.with(|calls| {
        calls.set(calls.get() + 1);
        calls.get()
    });
    if depth == 1 && !in_catalog_api_call() {
        super::last_failure::clear();
    }
}

/// Called by each exported agent's wrapper just before it returns.
#[no_mangle]
pub extern "C" fn corvid_library_leave() {
    WRAPPER_CALLS.with(|calls| calls.set(calls.get().saturating_sub(1)));
    leave();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// Two threads never run inside at once, and a thread re-enters freely.
    #[test]
    fn one_thread_at_a_time_and_reentrant() {
        let inside = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (inside, most) = (inside.clone(), most.clone());
                std::thread::spawn(move || {
                    for _ in 0..200 {
                        let _call = LibraryCall::enter();
                        corvid_library_enter();
                        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::yield_now();
                        inside.fetch_sub(1, Ordering::SeqCst);
                        corvid_library_leave();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1, "only one thread was ever inside");
    }
}
