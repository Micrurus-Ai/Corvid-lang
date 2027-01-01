//! The live progress of a run a built server admitted for a receipt
//! (`docs/proposals/run-receipts-on-a-built-server.md`, slice 2).
//!
//! The route runner gives the run a [`RunProgress`], the type `corvid serve`
//! gives its runs, so the program's fan-out reports to it exactly as the
//! interpreter's does. Every snapshot newer than the last one written goes
//! to the server as one [`PROGRESS_LINE`] on standard error, which the
//! server keeps and serves at `/runs/<run>` and `/runs/<run>/progress`. The
//! last one is written as the process ends, so the server holds every
//! change before it settles the run.
//!
//! The run's gate is the gate of the program's own code too, so a person
//! who cancels the run (slice 3) stops it at its next tool or model call,
//! as the interpreter does. The cancel arrives as the line [`CANCEL_LINE`]
//! on standard input, which the server keeps open after the call's body.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::run_progress::{ProgressSnapshot, RunProgress};
use crate::run_receipts::{progress_line, CANCEL_LINE, PROGRESS_LINE};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The run this process was admitted as, and the ID of the last snapshot
/// written of it.
struct Followed {
    progress: Arc<RunProgress>,
    written: Mutex<u64>,
}

static FOLLOWED: OnceLock<Followed> = OnceLock::new();

extern "C" {
    fn atexit(callback: extern "C" fn()) -> i32;
}

/// Report the progress of run `run`, which this process was just admitted
/// as, to the server: every later call reports its fan-out to it, and each
/// change is written as it happens and once more as the process ends.
/// When the server `listens` on standard input after the call's body, the
/// person's cancel is read from it.
pub(super) fn follow(run: &str, listens: bool) {
    let Some(bridge) = super::state::bridge_if_initialized() else { return };
    let progress = RunProgress::new(run);
    if FOLLOWED.set(Followed { progress: progress.clone(), written: Mutex::new(0) }).is_err() {
        return;
    }
    bridge.bind_run_progress(progress.clone());
    // The program's own code runs inside the run's gate, as on the
    // interpreter: every tool and model call asks it.
    #[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
    super::arm_scheduler::set_run_gate(progress.run_gate());
    if listens {
        let cancelled = progress.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if line.trim() == CANCEL_LINE {
                    cancelled.request_cancel();
                }
            }
        });
    }
    let mut updates = progress.subscribe();
    let handle = bridge.tokio_handle();
    std::thread::spawn(move || {
        while super::wait(&handle, updates.changed()).is_ok() {
            let snapshot = updates.borrow_and_update().clone();
            write(&snapshot);
        }
    });
    // SAFETY: `write_last` takes no arguments, returns nothing, and is safe
    // to call while the process ends.
    unsafe { atexit(write_last) };
}

/// Write `snapshot` when it is newer than the last one written, so the
/// server sees each change once and in order.
fn write(snapshot: &ProgressSnapshot) {
    let Some(followed) = FOLLOWED.get() else { return };
    let mut written = followed.written.lock().unwrap_or_else(PoisonError::into_inner);
    if snapshot.id > *written {
        eprintln!("{PROGRESS_LINE}{}", progress_line(snapshot));
        *written = snapshot.id;
    }
}

/// As the process ends: write the run's last change, should the writer
/// not have reached it yet.
extern "C" fn write_last() {
    if let Some(followed) = FOLLOWED.get() {
        write(&followed.progress.snapshot());
    }
}

/// Whether the person who started this process's run asked to cancel it.
pub(super) fn cancel_requested() -> bool {
    FOLLOWED.get().is_some_and(|followed| followed.progress.cancel_requested())
}
