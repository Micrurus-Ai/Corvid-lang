//! How a native program ends early: through the C library's `exit`, which
//! runs what the program registered with `atexit` (the runtime's shutdown,
//! which closes the trace, removes the trace of a process that was not a
//! run, sends the run to a collector, and removes a held upload) before
//! the process ends.
//!
//! `std::process::exit` does that on Linux and macOS, where it calls the C
//! library's `exit`, but not on Windows, where it ends the process at once
//! and nothing registered with `atexit` runs. A built server's check at
//! start and its readiness probes left a trace each in the traces
//! directory on Windows alone, for that reason. Every early end in native
//! code goes through [`end_process`], so the end is the same everywhere;
//! a test holds that no other way is used.
//!
//! The end is one thread's. `exit` runs the runtime's shutdown while the
//! program's other threads go on, and a thread blocked on the runtime (a
//! model call, a table write) then finds it gone. A panic there unwinds
//! into the compiled program's frames, which have no unwind tables, and
//! the process aborts with a signal before the end's own status: a built
//! server answered a request stopped at its time limit 500, not 504. So
//! once one thread ends the process, every other thread that would end
//! it, or whose wait fails as the runtime goes, holds and lets that end
//! finish ([`hold_if_ended_elsewhere`]), and says nothing while it holds.
//! A held thread may hold something the shutdown needs, so the hold is
//! bounded: past [`HOLD_BOUND`] the held thread ends the process at once,
//! with the status the ending thread chose, and the exit never waits for
//! ever on a thread it held.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

/// Set by the thread that ends the process.
static ENDING: AtomicBool = AtomicBool::new(false);
/// The status the thread that ends the process chose.
static ENDING_STATUS: AtomicI32 = AtomicI32::new(1);

/// How long a held thread lets the end take before it ends the process at
/// once. The shutdown closes the trace and may send the run to a
/// collector, which takes well under this; a shutdown still running after
/// it is waiting on the held thread.
const HOLD_BOUND: Duration = Duration::from_secs(10);

extern "C" {
    /// Ends the process at once, running nothing registered with `atexit`.
    #[link_name = "_exit"]
    fn c_library_exit_at_once(status: std::os::raw::c_int) -> !;
}

thread_local! {
    /// Whether this thread is the one ending the process.
    static ENDS_HERE: Cell<bool> = const { Cell::new(false) };
    /// A test's stand-in for another thread ending the process.
    #[cfg(test)]
    static ENDED_ELSEWHERE_FOR_A_TEST: Cell<bool> = const { Cell::new(false) };
}

/// Whether another thread is ending the process, or a request's stop at
/// its limit has begun on another thread and will end it.
pub(super) fn ended_elsewhere() -> bool {
    #[cfg(test)]
    if ENDED_ELSEWHERE_FOR_A_TEST.with(Cell::get) {
        return true;
    }
    (ENDING.load(Ordering::Acquire) && !ENDS_HERE.with(Cell::get)) || super::request_deadline::stopped_elsewhere()
}

/// Hold this thread, saying nothing, while another ends the process.
pub(super) fn hold_if_ended_elsewhere() {
    if ended_elsewhere() {
        hold()
    }
}

fn hold() -> ! {
    let held = Instant::now();
    loop {
        std::thread::park_timeout(Duration::from_millis(100));
        if ENDING.load(Ordering::Acquire) && held.elapsed() >= HOLD_BOUND {
            // SAFETY: `_exit` takes any status and does not return.
            unsafe { c_library_exit_at_once(ENDING_STATUS.load(Ordering::Acquire)) }
        }
    }
}

/// A test's stand-in for another thread ending the process, on this thread.
#[cfg(test)]
pub(super) fn pretend_ended_elsewhere() {
    ENDED_ELSEWHERE_FOR_A_TEST.with(|ended| ended.set(true));
}

extern "C" {
    #[link_name = "exit"]
    fn c_library_exit(status: std::os::raw::c_int) -> !;
}

/// End the process with `status`, after what the program registered with
/// `atexit` has run, on every platform.
pub fn end_process(status: i32) -> ! {
    use std::io::Write;
    // One thread ends the process; another that would holds, so the first
    // one's status is the process's.
    hold_if_ended_elsewhere();
    if ENDING.swap(true, Ordering::AcqRel) && !ENDS_HERE.with(Cell::get) {
        hold()
    }
    ENDING_STATUS.store(status, Ordering::Release);
    ENDS_HERE.with(|here| here.set(true));
    quiet_other_threads_panics();
    // What Rust buffers is written before the C library ends the process.
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // SAFETY: the C library's `exit` takes any status and does not return.
    unsafe { c_library_exit(status) }
}

/// A thread that panics as the runtime goes says nothing: the end's own
/// line says what happened. The panic hook cannot be changed on a thread
/// that is panicking, where trying is a second panic and the process
/// aborts before its status: an end reached while this thread unwinds
/// keeps the hook it has.
fn quiet_other_threads_panics() {
    if std::thread::panicking() {
        return;
    }
    let said = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !ended_elsewhere() {
            said(info)
        }
    }));
}

#[cfg(test)]
mod tests {
    /// Native code ends early only through `end_process`: a
    /// `std::process::exit` would skip the runtime's shutdown on Windows.
    #[test]
    fn native_code_ends_early_only_through_end_process() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("ffi_bridge");
        let forbidden = ["std::process", "::exit("].concat();
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for (number, line) in text.lines().enumerate() {
                    if line.contains(&forbidden) && !line.trim_start().starts_with("//") {
                        found.push(format!("{}:{}", path.file_name().unwrap().to_string_lossy(), number + 1));
                    }
                }
            }
        }
        assert!(found.is_empty(), "end the process with `super::process_end::end_process`, which runs the runtime's shutdown on Windows too: {found:?}");
    }

    /// A thread blocked on the runtime when another thread ends the process
    /// finds the runtime gone. It holds, saying nothing, and never unwinds:
    /// in a built program that unwinding reaches frames with no unwind
    /// tables, and the process aborts with a signal before the end's own
    /// status (a request stopped at its time limit was answered 500).
    #[test]
    fn a_wait_whose_runtime_goes_while_another_thread_ends_the_process_holds() {
        let (gone_tx, gone_rx) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || {
            super::pretend_ended_elsewhere();
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
            let handle = runtime.handle().clone();
            // The runtime goes, as `exit`'s shutdown takes it.
            drop(runtime);
            gone_tx.send(()).unwrap();
            super::super::waiting::wait(&handle, async { tokio::time::sleep(std::time::Duration::from_secs(60)).await });
        });
        gone_rx.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!waiter.is_finished(), "the wait held its thread, and did not unwind");
    }

    /// Without another thread ending the process, the failed wait's panic
    /// comes back to its caller as before.
    #[test]
    fn a_wait_whose_runtime_goes_otherwise_panics_as_before() {
        let waited = std::thread::spawn(|| {
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
            let handle = runtime.handle().clone();
            drop(runtime);
            super::super::waiting::wait(&handle, async { tokio::time::sleep(std::time::Duration::from_secs(60)).await });
        })
        .join();
        assert!(waited.is_err(), "the wait's panic came back to its caller");
    }

    /// An end reached while its thread unwinds, from a value dropped by a
    /// panic, ends the process as asked and does not abort it. It runs in a
    /// copy of this test binary, since an abort cannot be caught here.
    #[test]
    fn an_end_reached_while_its_thread_panics_does_not_abort() {
        const CHILD: &str = "CORVID_TEST_END_WHILE_PANICKING";
        if std::env::var_os(CHILD).is_some() {
            struct EndsOnDrop;
            impl Drop for EndsOnDrop {
                fn drop(&mut self) {
                    super::quiet_other_threads_panics();
                    let _ = std::io::Write::flush(&mut std::io::stdout());
                    // SAFETY: `_exit` takes any status and does not return.
                    unsafe { super::c_library_exit_at_once(7) }
                }
            }
            let _ends = EndsOnDrop;
            panic!("the thread panics, and its end runs as it unwinds");
        }
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe)
            .args(["--exact", "ffi_bridge::process_end::tests::an_end_reached_while_its_thread_panics_does_not_abort", "--test-threads=1"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(7), "the end's own status, not an abort: {}", String::from_utf8_lossy(&out.stderr));
    }

}
