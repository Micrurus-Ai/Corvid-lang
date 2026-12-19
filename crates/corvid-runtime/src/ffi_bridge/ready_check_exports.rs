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
    match ready(table) {
        Ok(()) => std::process::exit(0),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1)
        }
    }
}

fn ready(table: &RouteTable) -> Result<(), String> {
    let data_dir = std::env::var("CORVID_SERVE_DATA_DIR").ok().filter(|dir| !dir.trim().is_empty());
    let signs_in = table.identity.as_ref().is_some_and(|identity| identity.signs_in());
    match data_dir {
        Some(dir) => crate::readiness::stores_in(std::path::Path::new(dir.trim()), signs_in).map_err(|error| error.to_string()),
        // A server with no data directory keeps nothing on disk to check:
        // one whose routes read sessions does not start without it, and
        // one that holds requests for approval refuses each such request.
        None if table.holds_for_approval() => Err("approvals are kept under CORVID_SERVE_DATA_DIR, which is not set".into()),
        None => Ok(()),
    }
}
