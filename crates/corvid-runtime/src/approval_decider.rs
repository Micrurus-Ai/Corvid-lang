//! Who is deciding an approval, and whether they are still alive.
//!
//! A decision on an approval is begun, the held request runs, and the
//! decision is recorded. The process doing that is the decider. It takes
//! a name at random and, when the approvals are kept in a data directory
//! other processes share, holds a lock on a file of that name for as long
//! as it lives (`crate::live_process`). A decision begun by a decider
//! whose lock can be taken was interrupted: its process is gone and the
//! request may have run.
//!
//! `corvid serve` makes one decider at start and keeps it. A server that
//! runs one process per request makes one per decision.

use crate::live_process::LiveProcess;
use std::path::Path;

const DIRECTORY: &str = "deciders";

/// A process that may begin decisions. Dropped cleanly, it removes its
/// lock file, so nothing is left per decision.
#[derive(Debug)]
pub struct ApprovalDecider(LiveProcess);

impl ApprovalDecider {
    /// A decider for approvals kept under `data_dir`, which other
    /// processes may share.
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        LiveProcess::open(&data_dir.join(DIRECTORY)).map(Self)
    }

    /// A decider for approvals kept in this process's memory, which no
    /// other process can reach.
    pub fn alone() -> Result<Self, String> {
        LiveProcess::alone().map(Self)
    }

    /// The name decisions begun by this decider carry.
    pub fn name(&self) -> &str {
        self.0.name()
    }

    /// Whether the decider called `name`, for approvals kept under
    /// `data_dir`, is alive. Callable from any process. A name no decider
    /// could have taken is not alive, and no path is made from it.
    pub fn is_alive(data_dir: &Path, name: &str) -> bool {
        LiveProcess::is_alive(&data_dir.join(DIRECTORY), name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decider_is_alive_until_it_is_dropped_and_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let decider = ApprovalDecider::open(dir.path()).unwrap();
        let name = decider.name().to_string();
        assert!(ApprovalDecider::is_alive(dir.path(), &name));
        drop(decider);
        assert!(!ApprovalDecider::is_alive(dir.path(), &name));
        assert_eq!(std::fs::read_dir(dir.path().join(DIRECTORY)).unwrap().count(), 0, "a clean end leaves no file");
    }

    #[test]
    fn a_name_no_decider_takes_is_not_alive_and_reaches_no_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!ApprovalDecider::is_alive(dir.path(), "../outside"));
        assert!(!ApprovalDecider::is_alive(dir.path(), ""));
    }
}
