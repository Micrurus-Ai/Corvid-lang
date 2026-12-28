//! A process others can ask about: is it still alive?
//!
//! The process takes a name at random and, when what it works on is kept
//! in a directory other processes share, holds a lock on a file of that
//! name there for as long as it lives (`crate::process_lock`). The
//! operating system releases the lock when the process ends, however it
//! ends, so a name whose lock can be taken belongs to a process that is
//! gone. An approval's decider is one, and so is a server's start.
//!
//! This file is also written into the server `corvid build` makes
//! (`crate::LIVE_PROCESS_SOURCE`), whose start takes its lock by this same
//! code, so it reads nothing of the runtime but [`crate::process_lock`],
//! written in beside it, and is handed its random bytes
//! ([`LiveProcess::open_with`]).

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
    /// share, named from the random bytes `draw` gives.
    pub fn open_with(dir: &Path, draw: Draw) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create `{}`: {e}", dir.display()))?;
        // A name is new each time, so its lock is free unless
        // [`LiveProcess::forget_ended`], run by another process, took the
        // file between its making and its locking here. Then the file is
        // gone, or the lock is the other's for a moment, and the next name
        // is taken.
        let mut refused = String::new();
        for _ in 0..8 {
            let name = drawn_name(draw)?;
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
    /// process can reach, named from the random bytes `draw` gives.
    pub fn alone_with(draw: Draw) -> Result<Self, String> {
        Ok(Self { name: drawn_name(draw)?, held: None })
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

/// Fills its bytes from the operating system's random source, or says why
/// it cannot.
pub type Draw = fn(&mut [u8; 16]) -> Result<(), String>;

/// A name drawn at random: 16 bytes as 32 lowercase hex digits.
fn drawn_name(draw: Draw) -> Result<String, String> {
    let mut bytes = [0u8; 16];
    draw(&mut bytes).map_err(|e| format!("cannot draw a random name: {e}"))?;
    Ok(lower_hex(&bytes))
}

/// `bytes` as lowercase hex digits. Written here and not taken from
/// `corvid_hex`, because a built server carries this file as text
/// (`LIVE_PROCESS_SOURCE`) and its generated crate cannot depend on
/// `corvid_hex`. A test holds it equal to `corvid_hex::encode`.
fn lower_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes.iter().flat_map(|byte| [DIGITS[usize::from(byte >> 4)], DIGITS[usize::from(byte & 15)]]).map(char::from).collect()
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
    fn a_drawn_name_is_written_as_corvid_hex_writes_it() {
        let every_byte: Vec<u8> = (0..=255).collect();
        assert_eq!(lower_hex(&every_byte), corvid_hex::encode(&every_byte));
    }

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

    /// The name is the draw in lowercase hex, as `corvid_hex` writes it,
    /// so a name either draws is one [`lock_path`] accepts.
    #[test]
    fn a_name_is_its_draw_in_lowercase_hex() {
        let bytes: [u8; 16] = [0x00, 0x01, 0x7f, 0x80, 0xab, 0xcd, 0xef, 0xff, 9, 10, 11, 12, 13, 14, 15, 16];
        let draw: Draw = |out| {
            *out = [0x00, 0x01, 0x7f, 0x80, 0xab, 0xcd, 0xef, 0xff, 9, 10, 11, 12, 13, 14, 15, 16];
            Ok(())
        };
        let name = drawn_name(draw).unwrap();
        assert_eq!(name, corvid_hex::encode(&bytes));
        assert!(lock_path(Path::new("."), &name).is_some());
        let refused: Draw = |_| Err("no source".into());
        assert_eq!(drawn_name(refused).unwrap_err(), "cannot draw a random name: no source");
    }

    #[test]
    fn two_processes_have_two_names() {
        assert_ne!(LiveProcess::alone().unwrap().name(), LiveProcess::alone().unwrap().name());
    }
}
