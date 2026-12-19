//! What a server answers at `/readyz`: ready when the stores a request
//! needs answer, else 503 with [`NOT_READY`]. `corvid serve` checks the
//! stores it holds open; a built server's route runner opens the same
//! files in the data directory and checks them with [`stores_in`].

use crate::errors::RuntimeError;
use std::path::Path;

/// The `error` a server that is not ready answers with, in the body
/// `{"error":"not_ready"}`.
pub const NOT_READY: &str = "not_ready";

/// Whether the stores a server keeps in `data_dir` answer: the approval
/// queue always, and the sign-in store when the program signs people in.
/// Each is opened as a request opens it, so a store that cannot be opened
/// or read is a reason the server is not ready.
pub fn stores_in(data_dir: &Path, signs_in: bool) -> Result<(), RuntimeError> {
    crate::approval_queue::ApprovalQueueRuntime::open(crate::approval_queue::approval_store_in(data_dir))
        .map_err(|error| RuntimeError::Other(format!("approval queue unavailable: {error}")))?
        .check_readiness()?;
    if signs_in {
        crate::auth::SessionAuthRuntime::open(crate::route_policy::auth_store_in(data_dir))
            .map_err(|error| RuntimeError::Other(format!("sign-in store unavailable: {error}")))?
            .check_readiness()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_that_open_are_ready() {
        let dir = tempfile::tempdir().unwrap();
        stores_in(dir.path(), true).unwrap();
    }

    #[test]
    fn a_store_that_is_not_a_database_is_not_ready() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(crate::approval_queue::approval_store_in(dir.path()), "not a database, written over the queue's file").unwrap();
        let why = stores_in(dir.path(), false).unwrap_err().to_string();
        assert!(why.contains("approval queue unavailable"), "{why}");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(crate::route_policy::auth_store_in(dir.path()), "not a database, written over the sign-in store").unwrap();
        stores_in(dir.path(), false).expect("a program that signs nobody in does not read the sign-in store");
        let why = stores_in(dir.path(), true).unwrap_err().to_string();
        assert!(why.contains("sign-in store unavailable"), "{why}");
    }
}
