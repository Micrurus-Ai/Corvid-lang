//! Where a program's `traces:` block keeps its run traces, and for how
//! long (lineage L3b).
//!
//! A trace holds what people sent, so it is kept no longer than `keep:`:
//! files past it are deleted by [`TraceDirectory::sweep`]. The directory
//! is created private to the program's user on Unix. `corvid serve`
//! records one run per request here; `traces: none` records nothing, and
//! no directory is opened.

use crate::tracing::{fresh_run_id, Tracer};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A `traces:` block's directory, opened private, and how long a trace
/// in it is kept.
#[derive(Debug)]
pub struct TraceDirectory {
    dir: PathBuf,
    keep: Duration,
}

impl TraceDirectory {
    /// The directory `location` names, created private to this user, keeping
    /// each trace for `keep`. Fails when the location cannot be read or made.
    pub fn open(location: &corvid_ast::DatabaseLocation, keep: Duration) -> Result<Self, String> {
        let dir = crate::tables::resolve_location(location).map(PathBuf::from).map_err(|_| match location {
            corvid_ast::DatabaseLocation::Env(name) => {
                format!("traces are kept at the directory `{name}` names, but `{name}` is not set")
            }
            corvid_ast::DatabaseLocation::Path(path) => format!("the traces location `{path}` cannot be read"),
        })?;
        private_dir(&dir)?;
        Ok(Self { dir, keep })
    }

    /// A new run's tracer, writing one file under the location.
    pub fn open_run(&self) -> Tracer {
        Tracer::open(&self.dir, fresh_run_id())
    }

    /// Delete the trace files older than `keep:`. Returns how many went.
    pub fn sweep(&self) -> usize {
        sweep_older_than(&self.dir, self.keep, SystemTime::now())
    }
}

/// Delete each `.jsonl` file under `dir` last written before `now - keep`.
fn sweep_older_than(dir: &Path, keep: Duration, now: SystemTime) -> usize {
    let Some(cutoff) = now.checked_sub(keep) else { return 0 };
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .filter(|entry| entry.metadata().and_then(|m| m.modified()).is_ok_and(|written| written < cutoff))
        .filter(|entry| std::fs::remove_file(entry.path()).is_ok())
        .count()
}

#[cfg(unix)]
fn private_dir(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if !dir.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| format!("cannot create the traces directory `{}`: {e}", dir.display()))?;
    }
    let meta = std::fs::metadata(dir).map_err(|e| format!("cannot read `{}`: {e}", dir.display()))?;
    if !meta.is_dir() {
        return Err(format!("the traces location `{}` is not a directory", dir.display()));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("cannot make `{}` private: {e}", dir.display()))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create the traces directory `{}`: {e}", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sweep_removes_only_traces_past_their_keep() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.jsonl");
        let fresh = dir.path().join("fresh.jsonl");
        let other = dir.path().join("notes.txt");
        for path in [&old, &fresh, &other] {
            std::fs::write(path, b"{}").unwrap();
        }
        let two_days_ago = SystemTime::now() - Duration::from_secs(48 * 3600);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(two_days_ago).unwrap();
        std::fs::File::options().write(true).open(&other).unwrap().set_modified(two_days_ago).unwrap();
        let removed = sweep_older_than(dir.path(), Duration::from_secs(24 * 3600), SystemTime::now());
        assert_eq!(removed, 1);
        assert!(!old.exists() && fresh.exists(), "only the old trace goes");
        assert!(other.exists(), "a file that is not a trace is never touched");
    }
}
