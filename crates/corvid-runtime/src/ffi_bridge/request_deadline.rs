//! A route runner's own deadline: the time limit its server, route or
//! action declares (`timeout: 30s`), kept by the runner itself
//! (docs/proposals/a-request-time-limit-is-declared.md).
//!
//! A runner stopped from outside can leave nothing behind: no end to its
//! run's trace, no end to its call's record. So the runner watches its own
//! clock, and at the limit it stops the program as any declared stop does
//! ([`crate::public_failure_text::TypedStop::RequestLate`]): the run's trace
//! ends failed with the sentence, an action's call is ended failed with it,
//! the caller is answered `504` with it, and the process ends. A block
//! `atomic:` left open never commits, so the database keeps none of it. The
//! built server still ends a runner that outlives its limit by a moment, as
//! the last guard.
//!
//! The answer and the stop are decided once, under one lock: a run that
//! answers first is never stopped, and a run stopped first never answers.
//! A stream is held to the limit for each wait between items, and the time
//! its caller takes to read an item does not count: the clock is off from
//! when an item is written until the caller has taken it. A commit that has
//! begun ends whole, committed or not, before any stop.
//!
//! A request held for a person is answered `202` and its runner ends; the
//! approved request runs again in a runner of its own, with its whole limit,
//! which the approval's runner that started it holds it to by a moment, as
//! the server holds a route's runner.

use std::cell::Cell;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use corvid_ast::RequestLimit;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Running,
    Answered,
    Late,
}

struct Clock {
    phase: Phase,
    seconds: u64,
    deadline: Instant,
    committing: bool,
    /// An item is being written, and the caller has not taken it yet.
    writing: bool,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static WAKE: Condvar = Condvar::new();

thread_local! {
    /// Whether this thread is the one stopping the run at its limit, whose
    /// own answer is the stop's.
    static STOPPING: Cell<bool> = const { Cell::new(false) };
}

/// Start the clock of the request this runner serves, under `limit`.
/// Nothing is watched without a declared number of seconds.
pub(super) fn start(limit: RequestLimit) {
    let Some(seconds) = limit.seconds() else { return };
    let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if clock.is_some() {
        return;
    }
    *clock = Some(Clock { phase: Phase::Running, seconds, deadline: Instant::now() + Duration::from_secs(seconds), committing: false, writing: false });
    drop(clock);
    let _ = std::thread::Builder::new().name("corvid-request-limit".into()).spawn(watch);
}

/// Wait for the deadline, and stop the run at it unless it answered first.
fn watch() {
    let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        let Some(running) = clock.as_mut() else { return };
        if running.phase != Phase::Running {
            return;
        }
        let now = Instant::now();
        if running.committing || running.writing {
            clock = WAKE.wait(clock).unwrap_or_else(|poisoned| poisoned.into_inner());
        } else if now >= running.deadline {
            running.phase = Phase::Late;
            let seconds = running.seconds;
            drop(clock);
            stop_late(seconds);
        } else {
            let left = running.deadline - now;
            clock = WAKE.wait_timeout(clock, left).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
        }
    }
}

/// Stop the run at its limit: its trace ends failed with the sentence, and
/// the stop answers its caller and ends its call's record.
fn stop_late(seconds: u64) -> ! {
    STOPPING.with(|stopping| stopping.set(true));
    let stop = crate::public_failure_text::TypedStop::RequestLate { seconds };
    let sentence = stop.detail();
    crate::native_trace::run_failed(&sentence);
    // The process ends now: a thread still waiting on a call holds and
    // says nothing (`process_end`), so the log keeps only the stop's line.
    super::outage::stop_program(&format!("corvid: {sentence}"), Some(stop))
}

/// Whether the run may write its answer: it may, unless the stop came
/// first. Once it may, the clock is off and the run is never stopped.
pub(super) fn may_answer() -> bool {
    if STOPPING.with(Cell::get) {
        return true;
    }
    let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match clock.as_mut() {
        None => true,
        Some(running) if running.phase == Phase::Late => false,
        Some(running) => {
            running.phase = Phase::Answered;
            WAKE.notify_all();
            true
        }
    }
}

/// Write the answer only if the run may, and otherwise wait for the stop
/// that came first to end the process.
pub(super) fn answer_or_wait() {
    if !may_answer() {
        wait_for_the_stop();
    }
}

/// A stream sends an item with `write`: it may, unless the stop came
/// first. The clock is off while `write` waits for the caller to take the
/// item, and starts again for the wait for the next one once it has.
pub(super) fn item_or_wait(write: impl FnOnce()) {
    if STOPPING.with(Cell::get) {
        write();
        return;
    }
    {
        let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match clock.as_mut() {
            Some(running) if running.phase == Phase::Late => {
                drop(clock);
                wait_for_the_stop();
            }
            Some(running) => running.writing = true,
            None => {}
        }
    }
    write();
    let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(running) = clock.as_mut() {
        running.writing = false;
        running.deadline = Instant::now() + Duration::from_secs(running.seconds);
        WAKE.notify_all();
    }
}

/// Run `commit` whole before any stop: a run past its limit commits
/// nothing, and a commit that has begun ends, committed or not, before the
/// run is stopped.
pub(super) fn whole<T>(commit: impl FnOnce() -> T) -> T {
    {
        let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match clock.as_mut() {
            Some(running) if running.phase == Phase::Late && !STOPPING.with(Cell::get) => {
                drop(clock);
                wait_for_the_stop();
            }
            Some(running) => running.committing = true,
            None => {}
        }
    }
    let done = commit();
    let mut clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(running) = clock.as_mut() {
        running.committing = false;
        WAKE.notify_all();
    }
    done
}

/// Whether a stop at the limit has begun on another thread: it will end
/// the process, and this thread must not end it first.
pub(super) fn stopped_elsewhere() -> bool {
    if STOPPING.with(Cell::get) {
        return false;
    }
    let clock = CLOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    clock.as_ref().is_some_and(|running| running.phase == Phase::Late)
}

/// Hold this thread while the stop that came first ends the process.
fn wait_for_the_stop() -> ! {
    loop {
        std::thread::park();
    }
}
