//! What a built server's runner does for its start
//! (`docs/proposals/a-built-server-holds-its-own-start.md`).
//!
//! A built server's parent holds its start's lock itself, by the runtime's
//! own lock code written into it, so the lock ends the instant the server
//! does. Ending calls needs the activity store, which the parent does not
//! carry, so it starts a runner for each of two short jobs:
//!
//! - with [`END_ENDED_ENV`], once it holds its lock: end the calls of every
//!   start that has ended;
//! - with [`END_OWN_ENV`], when it stops on purpose: end the calls its own
//!   start, named in [`SERVER_START_ENV`], is cutting off.
//!
//! Each run says what it ended, as `corvid serve` does, and exits.

use crate::activity::ActivityStore;
use crate::unanswered_calls::{self, END_ENDED_ENV, END_OWN_ENV, SERVER_START_ENV};

/// When the server asks this runner for one of its start's jobs, do it and
/// exit; otherwise return.
pub(super) fn run_when_asked() {
    let asked = |name: &str| std::env::var(name).ok().as_deref() == Some("1");
    let (ended_starts, own) = (asked(END_ENDED_ENV), asked(END_OWN_ENV));
    if !ended_starts && !own {
        return;
    }
    super::state::not_a_run_from_now();
    let stop = super::route_runner_exports::stop;
    let data_dir = crate::data_dir::from_environment().unwrap_or_else(|error| stop(error.to_string()));
    let Some(data_dir) = data_dir else {
        // A server that keeps nothing keeps no start, and asks for neither.
        super::process_end::end_process(0)
    };
    let start = std::env::var(SERVER_START_ENV).unwrap_or_default();
    if start.trim().is_empty() {
        stop(format!("this server's start was not named to its runner in {SERVER_START_ENV}"));
    }
    let store = ActivityStore::open(data_dir.join("activity.sqlite"))
        .map(|store| store.held_by(start.trim()))
        .unwrap_or_else(|error| stop(format!("the activity store failed: {error}")));
    let said = if ended_starts {
        unanswered_calls::end_calls_of_ended_starts(&store, Some(&data_dir), now_ms()).map(unanswered_calls::said_at_start)
    } else {
        unanswered_calls::end_calls_of_start(&store, start.trim(), now_ms()).map(unanswered_calls::said_at_stop)
    };
    match said {
        Ok(Some(said)) => eprintln!("corvid server: {said}"),
        Ok(None) => {}
        Err(problem) => eprintln!("corvid server: the activity store failed: {problem}"),
    }
    super::process_end::end_process(0)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}
