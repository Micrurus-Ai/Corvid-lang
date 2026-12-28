//! The runner a built server keeps to hold its start
//! (`docs/proposals/a-request-that-never-answered-is-recorded.md`, "What a
//! built server calls").
//!
//! A built server's parent carries no runtime, so one runner, started with
//! [`HOLD_START_ENV`], holds the [`ServerStart`] for it: the lock others
//! ask to learn whether this server is alive. The runner ends the calls of
//! servers that have ended, prints the start's ID for the parent to hand
//! every route runner, and holds the lock until the parent closes its
//! input. Told [`STOP_LINE`] first, it ends the calls this start is cutting
//! off, as `corvid serve` does when it stops.

use crate::activity::ActivityStore;
use crate::unanswered_calls::{self, ServerStart, HOLD_START_ENV, STOP_LINE};
use std::io::{BufRead, Write};

/// When the server asks this runner to hold its start, do so until the
/// server lets it go; otherwise return.
pub(super) fn hold_when_asked() {
    if std::env::var(HOLD_START_ENV).ok().as_deref() != Some("1") {
        return;
    }
    super::state::not_a_run_from_now();
    let stop = super::route_runner_exports::stop;
    let data_dir = crate::data_dir::from_environment().unwrap_or_else(|error| stop(format!("corvid: {error}")));
    let start = ServerStart::begin(data_dir.as_deref()).unwrap_or_else(|error| stop(format!("corvid: this server cannot record its start: {error}")));
    let store = match &data_dir {
        Some(dir) => Some(
            ActivityStore::open(dir.join("activity.sqlite"))
                .map(|store| store.held_by(start.id()))
                .unwrap_or_else(|error| stop(format!("corvid: the activity store failed: {error}"))),
        ),
        None => None,
    };
    if let Some(store) = &store {
        match unanswered_calls::end_calls_of_ended_starts(store, data_dir.as_deref(), now_ms()) {
            Ok(ended) => {
                if let Some(said) = unanswered_calls::said_at_start(ended) {
                    eprintln!("corvid server: {said}");
                }
            }
            Err(problem) => eprintln!("corvid server: the activity store failed: {problem}"),
        }
    }
    {
        let mut out = std::io::stdout();
        if writeln!(out, "{}", start.id()).and_then(|()| out.flush()).is_err() {
            super::process_end::end_process(0);
        }
    }
    // The server holds this runner's input open while it runs. A server
    // that stops on purpose says so first; one that was killed just closes
    // it, and the next start ends what it left.
    let mut line = String::new();
    let mut input = std::io::stdin().lock();
    while input.read_line(&mut line).is_ok_and(|read| read > 0) {
        if line.trim() == STOP_LINE {
            if let Some(store) = &store {
                match unanswered_calls::end_calls_of(store, &start, now_ms()) {
                    Ok(ended) => {
                        if let Some(said) = unanswered_calls::said_at_stop(ended) {
                            eprintln!("corvid server: {said}");
                        }
                    }
                    Err(problem) => eprintln!("corvid server: the activity store failed: {problem}"),
                }
            }
            break;
        }
        line.clear();
    }
    drop(start);
    super::process_end::end_process(0)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}
