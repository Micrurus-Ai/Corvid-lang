//! A built server's `/readyz`, asked of its route runner with
//! [`READY_CHECK_ENV`] set: the runner checks the stores the program keeps
//! in its data directory (`crate::readiness::stores_in`, as `corvid serve`
//! checks its own), exits 0 when they answer, and otherwise says why on
//! its error stream and exits 1. The server answers 503 with
//! `{"error":"not_ready"}`, as `corvid serve` does.

use super::route_runner_exports::RouteTable;

/// The server sets it to `1` to ask whether the program's stores answer.
pub const READY_CHECK_ENV: &str = "CORVID_READY_CHECK";

/// When the server asked whether it is ready, answer and end the run.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var(READY_CHECK_ENV).as_deref() != Ok("1") {
        return;
    }
    super::state::not_a_run();
    match ready(table) {
        Ok(()) => super::process_end::end_process(0),
        Err(why) => {
            say!("{why}");
            super::process_end::end_process(1)
        }
    }
}

fn ready(table: &RouteTable) -> Result<(), String> {
    let signs_in = table.identity.as_ref().is_some_and(|identity| identity.signs_in());
    ready_with(signs_in, table.holds_for_approval())
}

/// When the server asked whether it is ready, answer for a server built
/// from a program with no routes and no actions, whose handler is its
/// entry program: nobody signs in there and nothing is held for approval,
/// so its stores are checked as a route runner's would be. Ends the run
/// before the entry agent can run.
pub(super) fn answer_for_an_entry_program() {
    if std::env::var(READY_CHECK_ENV).as_deref() != Ok("1") {
        return;
    }
    super::state::not_a_run();
    match ready_with(false, false) {
        Ok(()) => super::process_end::end_process(0),
        Err(why) => {
            say!("{why}");
            super::process_end::end_process(1)
        }
    }
}

/// Whether the stores answer, for a program that signs people in when
/// `signs_in` and holds requests for approval when `holds_for_approval`.
fn ready_with(signs_in: bool, holds_for_approval: bool) -> Result<(), String> {
    let data_dir = crate::data_dir::from_environment()?;
    match data_dir {
        Some(dir) => crate::readiness::stores_in(&dir, signs_in, crate::sign_in::dev::asked_by_the_server()).map_err(|error| error.to_string()),
        // A server with no data directory keeps nothing on disk to check:
        // one whose routes read sessions does not start without it, and
        // one that holds requests for approval refuses each such request.
        None if holds_for_approval => Err("approvals are kept under CORVID_SERVE_DATA_DIR, which is not set".into()),
        None => Ok(()),
    }
}
