//! A lock on a file that says "the process that took this is alive".
//!
//! The operating system releases the lock when the process ends, however
//! it ends, so a lock that can be taken belongs to a process that is
//! gone. Held uploads tell a live server's directory from a dead one's
//! this way, and an approval tells a decision in progress from one that
//! was interrupted.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Why a lock could not be held.
#[derive(Debug)]
pub enum CannotHold {
    /// The file could not be created or opened.
    Create(io::Error),
    /// The file is there and another holder has its lock.
    Lock(String),
}

/// Create the file at `path` when missing and take its lock. The lock is
/// held for as long as the returned file lives.
pub fn hold(path: &Path) -> Result<File, CannotHold> {
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(path).map_err(CannotHold::Create)?;
    file.try_lock().map_err(|e| CannotHold::Lock(e.to_string()))?;
    Ok(file)
}

/// Whether nothing holds the lock at `path`: the lock can be taken, or
/// there is no file. The lock taken to find out is released at once.
pub fn is_free(path: &Path) -> bool {
    match OpenOptions::new().write(true).open(path) {
        Ok(file) => file.try_lock().is_ok(),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_lock_is_not_free_until_its_holder_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("alive.lock");
        assert!(is_free(&path), "no file, so nothing holds it");
        let held = hold(&path).expect("free to take");
        assert!(!is_free(&path), "held");
        assert!(matches!(hold(&path), Err(CannotHold::Lock(_))), "one holder at a time");
        drop(held);
        assert!(is_free(&path), "free once the holder is gone, with the file still there");
    }
}
