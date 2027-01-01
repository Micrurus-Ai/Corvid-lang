//! A compiled program run as a durable job (native durable jobs ND-1): its
//! runtime bound to the job a worker names, and the outcome record the run
//! leaves for that worker.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::runtime::Runtime;
use crate::worker_pool::JobOutcome;

/// The durable job a worker runs this binary as, from `CORVID_JOB_QUEUE`
/// (the queue's database) and `CORVID_JOB_ID` (native durable jobs ND-1):
/// the runtime is bound to it as the interpreter's worker binds its run, so
/// every model and tool call is journaled in the same rows and a run that
/// starts again, on either tier, repeats nothing. Neither set: an ordinary
/// run. One without the other, or a queue that cannot be opened, refuses to
/// start rather than run unjournaled.
/// The setting a worker starts a job runner with when it holds the runner's
/// standard input open for as long as the worker lives. When that input
/// closes, the worker has gone, however it went, and its lease will run
/// out: the runner stops, with everything it started, so the job is not
/// done twice when another worker takes it ([`stop_when_the_worker_goes`]).
pub const WORKER_HOLDS_INPUT_ENV: &str = "CORVID_JOB_WORKER_HOLDS_INPUT";

pub(super) fn bound_to_durable_job(runtime: Runtime) -> Result<Runtime, String> {
    let queue = std::env::var_os("CORVID_JOB_QUEUE").filter(|value| !value.is_empty());
    let job = std::env::var("CORVID_JOB_ID").ok().filter(|value| !value.is_empty());
    match (queue, job) {
        (None, None) => Ok(runtime),
        (Some(queue), Some(job)) => {
            stop_when_the_worker_goes();
            let opened = crate::queue::DurableQueueRuntime::open(&queue)
                .map_err(|error| format!("corvid: the durable job's queue `{}` cannot be opened: {error}", std::path::Path::new(&queue).display()))?;
            Ok(runtime.with_durable_job(std::sync::Arc::new(opened), job))
        }
        (Some(_), None) => Err("corvid: CORVID_JOB_QUEUE is set without CORVID_JOB_ID; a durable job names both".to_string()),
        (None, Some(_)) => Err("corvid: CORVID_JOB_ID is set without CORVID_JOB_QUEUE; a durable job names both".to_string()),
    }
}

/// Leave `outcome` for the worker: the [`JobOutcome`]'s JSON form, written
/// to the file `CORVID_JOB_OUTCOME` names, or to standard error without one
/// so a person running the binary by hand sees it. A record that cannot be
/// written stops the run with status 1, never leaving the worker to guess.
pub(crate) fn record(outcome: &JobOutcome) {
    let text = match serde_json::to_string(outcome) {
        Ok(text) => text,
        Err(error) => {
            say!("corvid: the job's outcome could not be written as JSON: {error}");
            super::process_end::end_process(1);
        }
    };
    match std::env::var_os("CORVID_JOB_OUTCOME").filter(|path| !path.is_empty()) {
        Some(path) => {
            if let Err(error) = std::fs::write(&path, &text) {
                say!("corvid: the job's outcome could not be recorded at `{}`: {error}", std::path::Path::new(&path).display());
                super::process_end::end_process(1);
            }
        }
        None => say!("{text}"),
    }
}

/// When the worker that started this job runner holds its input
/// ([`WORKER_HOLDS_INPUT_ENV`]), watch it: when it closes, stop at once,
/// with every process this runner started. Nothing is recorded, since no
/// worker is left to read it; the job's journal keeps what was done, and
/// the worker that takes the job next repeats none of it.
fn stop_when_the_worker_goes() {
    if std::env::var(WORKER_HOLDS_INPUT_ENV).ok().as_deref() != Some("1") {
        return;
    }
    std::thread::spawn(|| {
        use std::io::Read;
        let mut sink = [0u8; 64];
        while std::io::stdin().read(&mut sink).is_ok_and(|read| read > 0) {}
        stop_everything_started_here();
    });
}

/// Stop this process and everything it started. On Unix a worker starts the
/// runner leading its own process group, and the whole group is killed; a
/// runner that leads none is killed alone. On Windows the runner ends
/// itself, and a process it started goes on (readiness 718).
#[cfg(unix)]
fn stop_everything_started_here() -> ! {
    extern "C" {
        fn getpgrp() -> i32;
        fn getpid() -> i32;
        fn kill(pid: i32, signal: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // SAFETY: these take and return plain integers and touch no memory. A
    // kill sent to zero reaches every process of this process's group.
    unsafe {
        let target = if getpgrp() == getpid() { 0 } else { getpid() };
        kill(target, SIGKILL);
    }
    // A kill of this process does not return; should it, nothing goes on.
    loop {
        std::thread::park();
    }
}

#[cfg(windows)]
fn stop_everything_started_here() -> ! {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: the current process's handle needs no closing, and ending it
    // touches no memory of Rust's.
    unsafe {
        TerminateProcess(GetCurrentProcess(), 1);
    }
    loop {
        std::thread::park();
    }
}

#[cfg(not(any(unix, windows)))]
fn stop_everything_started_here() -> ! {
    loop {
        std::thread::park();
    }
}
