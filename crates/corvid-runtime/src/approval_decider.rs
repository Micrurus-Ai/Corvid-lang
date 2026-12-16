//! Who is deciding an approval, and whether they are still alive.
//!
//! A decision on an approval is begun, the held request runs, and the
//! decision is recorded. The process doing that is the decider. It takes
//! a name at random and, when the approvals are kept in a data directory
//! other processes share, holds a lock on a file of that name for as long
//! as it lives. A decision begun by a decider whose lock can be taken was
//! interrupted: its process is gone and the request may have run.
//!
//! `corvid serve` makes one decider at start and keeps it. A server that
//! runs one process per request makes one per decision.

use crate::held_upload::random_name;
use crate::process_lock::{self, CannotHold};
use std::fs::File;
use std::path::{Path, PathBuf};

const DIRECTORY: &str = "deciders";

/// A process that may begin decisions. Dropped cleanly, it removes its
/// lock file, so nothing is left per decision.
#[derive(Debug)]
pub struct ApprovalDecider {
    name: String,
    held: Option<(PathBuf, File)>,
}

impl ApprovalDecider {
    /// A decider for approvals kept under `data_dir`, which other
    /// processes may share.
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        let dir = data_dir.join(DIRECTORY);
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create `{}`: {e}", dir.display()))?;
        let name = random_name()?;
        let path = lock_path(data_dir, &name).expect("a random name is a plain name");
        let lock = process_lock::hold(&path).map_err(|e| match e {
            CannotHold::Create(e) => format!("cannot create `{}`: {e}", path.display()),
            CannotHold::Lock(e) => format!("cannot lock `{}`: {e}", path.display()),
        })?;
        Ok(Self { name, held: Some((path, lock)) })
    }

    /// A decider for approvals kept in this process's memory, which no
    /// other process can reach.
    pub fn alone() -> Result<Self, String> {
        Ok(Self { name: random_name()?, held: None })
    }

    /// The name decisions begun by this decider carry.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the decider called `name`, for approvals kept under
    /// `data_dir`, is alive. Callable from any process. A name no decider
    /// could have taken is not alive, and no path is made from it.
    pub fn is_alive(data_dir: &Path, name: &str) -> bool {
        lock_path(data_dir, name).is_some_and(|path| !process_lock::is_free(&path))
    }
}

impl Drop for ApprovalDecider {
    fn drop(&mut self) {
        if let Some((path, lock)) = self.held.take() {
            drop(lock);
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The lock file of the decider called `name`, when `name` is one a
/// decider takes: 32 lowercase hex digits.
fn lock_path(data_dir: &Path, name: &str) -> Option<PathBuf> {
    let plain = name.len() == 32 && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    plain.then(|| data_dir.join(DIRECTORY).join(format!("{name}.lock")))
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

    /// A process that died did not run its drop: the file stays and its
    /// lock is free.
    #[test]
    fn a_decider_whose_process_ended_without_cleaning_up_is_not_alive() {
        let dir = tempfile::tempdir().unwrap();
        let mut decider = ApprovalDecider::open(dir.path()).unwrap();
        let name = decider.name().to_string();
        let (_path, lock) = decider.held.take().unwrap();
        drop(lock);
        assert!(!ApprovalDecider::is_alive(dir.path(), &name));
    }

    #[test]
    fn a_name_no_decider_takes_is_not_alive_and_reaches_no_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("outside.lock"), b"").unwrap();
        let _held = process_lock::hold(&dir.path().join("outside.lock")).unwrap();
        assert!(!ApprovalDecider::is_alive(dir.path(), "../outside"));
        assert!(!ApprovalDecider::is_alive(dir.path(), ""));
    }

    #[test]
    fn two_deciders_have_two_names() {
        assert_ne!(ApprovalDecider::alone().unwrap().name(), ApprovalDecider::alone().unwrap().name());
    }
}
