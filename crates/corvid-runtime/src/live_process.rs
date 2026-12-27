//! A process others can ask about: is it still alive?
//!
//! The process takes a name at random and, when what it works on is kept
//! in a directory other processes share, holds a lock on a file of that
//! name there for as long as it lives (`crate::process_lock`). The
//! operating system releases the lock when the process ends, however it
//! ends, so a name whose lock can be taken belongs to a process that is
//! gone. An approval's decider is one, and so is a server's start.

use crate::held_upload::random_name;
use crate::process_lock::{self, CannotHold};
use std::fs::File;
use std::path::{Path, PathBuf};

/// A process with a name others can ask about. Dropped cleanly, it
/// removes its lock file, so nothing is left behind.
#[derive(Debug)]
pub struct LiveProcess {
    name: String,
    held: Option<(PathBuf, File)>,
}

impl LiveProcess {
    /// A process whose lock is kept in `dir`, which other processes may
    /// share.
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create `{}`: {e}", dir.display()))?;
        // A name is new each time, so its lock is free unless
        // [`LiveProcess::forget_ended`], run by another process, took the
        // file between its making and its locking here. Then the file is
        // gone, or the lock is the other's for a moment, and the next name
        // is taken.
        let mut refused = String::new();
        for _ in 0..8 {
            let name = random_name()?;
            let path = lock_path(dir, &name).expect("a random name is a plain name");
            match process_lock::hold(&path) {
                Ok(lock) if path.exists() => return Ok(Self { name, held: Some((path, lock)) }),
                Ok(_) => refused = format!("`{}` was removed as it was locked", path.display()),
                Err(CannotHold::Lock(e)) => refused = format!("cannot lock `{}`: {e}", path.display()),
                Err(CannotHold::Create(e)) => return Err(format!("cannot create `{}`: {e}", path.display())),
            }
        }
        Err(refused)
    }

    /// Remove from `dir` the lock file of each process that ended without
    /// removing its own: one that was killed. Each file's lock is taken
    /// first and held while the file is removed, so a process that is
    /// alive keeps its file, and one just beginning sees that its file is
    /// gone and takes another ([`LiveProcess::open`]).
    pub fn forget_ended(dir: &Path) {
        let Ok(files) = std::fs::read_dir(dir) else { return };
        for file in files.flatten() {
            let path = file.path();
            let is_a_lock = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(".lock")).is_some_and(|name| lock_path(dir, name).is_some());
            if !is_a_lock {
                continue;
            }
            if let Ok(_held) = process_lock::hold(&path) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    /// A process whose work is kept in its own memory, which no other
    /// process can reach.
    pub fn alone() -> Result<Self, String> {
        Ok(Self { name: random_name()?, held: None })
    }

    /// The name this process took.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the process called `name`, whose lock is kept in `dir`, is
    /// alive. Callable from any process. A name no process could have
    /// taken is not alive, and no path is made from it.
    pub fn is_alive(dir: &Path, name: &str) -> bool {
        lock_path(dir, name).is_some_and(|path| !process_lock::is_free(&path))
    }
}

impl Drop for LiveProcess {
    fn drop(&mut self) {
        if let Some((path, lock)) = self.held.take() {
            drop(lock);
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The lock file of the process called `name`, when `name` is one a
/// process takes: 32 lowercase hex digits.
fn lock_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let plain = name.len() == 32 && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    plain.then(|| dir.join(format!("{name}.lock")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_alive_until_it_is_dropped_and_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let process = LiveProcess::open(dir.path()).unwrap();
        let name = process.name().to_string();
        assert!(LiveProcess::is_alive(dir.path(), &name));
        drop(process);
        assert!(!LiveProcess::is_alive(dir.path(), &name));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "a clean end leaves no file");
    }

    /// A process that died did not run its drop: the file stays and its
    /// lock is free.
    #[test]
    fn a_process_that_ended_without_cleaning_up_is_not_alive() {
        let dir = tempfile::tempdir().unwrap();
        let mut process = LiveProcess::open(dir.path()).unwrap();
        let name = process.name().to_string();
        let (_path, lock) = process.held.take().unwrap();
        drop(lock);
        assert!(!LiveProcess::is_alive(dir.path(), &name));
    }

    #[test]
    fn a_name_no_process_takes_is_not_alive_and_reaches_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let locks = dir.path().join("locks");
        std::fs::create_dir_all(&locks).unwrap();
        std::fs::write(dir.path().join("outside.lock"), b"").unwrap();
        let _held = process_lock::hold(&dir.path().join("outside.lock")).unwrap();
        assert!(!LiveProcess::is_alive(&locks, "../outside"));
        assert!(!LiveProcess::is_alive(&locks, ""));
    }

    /// A killed process leaves its file. Forgetting the ended removes it,
    /// and leaves the file of a process still alive and any file that is
    /// no process's lock.
    #[test]
    fn forgetting_the_ended_removes_only_their_files() {
        let dir = tempfile::tempdir().unwrap();
        let alive = LiveProcess::open(dir.path()).unwrap();
        let mut killed = LiveProcess::open(dir.path()).unwrap();
        let (killed_path, lock) = killed.held.take().unwrap();
        drop(lock);
        std::fs::write(dir.path().join("notes.txt"), b"kept").unwrap();
        LiveProcess::forget_ended(dir.path());
        assert!(!killed_path.exists(), "the killed process's file is removed");
        assert!(LiveProcess::is_alive(dir.path(), alive.name()), "a live process keeps its lock");
        assert!(dir.path().join("notes.txt").exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn two_processes_have_two_names() {
        assert_ne!(LiveProcess::alone().unwrap().name(), LiveProcess::alone().unwrap().name());
    }
}
