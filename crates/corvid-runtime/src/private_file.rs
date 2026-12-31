//! A file holding a credential, private to its owner: no group or other
//! permission on Unix, and on Windows no read permission for anyone but
//! its owner, this process's own user, `SYSTEM` and Administrators.
//! `corvid act --token-file` refuses a grant's token file that fails the
//! check, as SSH refuses a key file, and `write_private` writes a file
//! that passes it, on both systems, or refuses to write it.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Whether someone other than the file's owner (and the system and its
/// administrators, who can read anything) may read `path`. It answers for
/// a directory too: whether others may list or enter it
/// ([`crate::private_dir`]).
pub fn others_can_read(path: &Path) -> Result<bool, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        Ok(meta.permissions().mode() & 0o077 != 0)
    }
    #[cfg(windows)]
    {
        crate::private_windows::others_can_read(path)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Err("this platform has no file permissions Corvid can check".into())
    }
}

/// Write `contents` to `path` so that only this process's own user can
/// read it, replacing any file already there. Where privacy cannot be set
/// and checked, nothing is written and the error says why. What cannot be
/// had a second time is written through a [`PrivateFile`] made first.
pub fn write_private(path: &Path, contents: &[u8]) -> Result<(), String> {
    PrivateFile::beside(path)?.put(contents)
}

/// [`write_private`], except that a file already at `path` is kept: then
/// nothing is written and the answer is `false`. The new file is linked
/// into place, which never replaces one, so when two processes both write
/// a first copy, one of them wins whole, and no reader ever sees a file
/// half written.
pub fn write_private_new(path: &Path, contents: &[u8]) -> Result<bool, String> {
    let mut staged = PrivateFile::beside(path)?;
    staged.fill(contents)?;
    match std::fs::hard_link(&staged.staged, path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(format!("cannot put the new file in place at `{}`: {e}", path.display())),
    }
}

/// A private file made, still empty, beside the path it is for. A caller
/// about to receive something it cannot ask for twice makes one first, so
/// that a path nothing can be written to is found while nothing is lost.
/// Dropped before [`put`](Self::put), it leaves nothing behind.
pub struct PrivateFile {
    path: PathBuf,
    /// In `path`'s own directory, so the move into place stays on one
    /// filesystem.
    staged: PathBuf,
    /// Closed once it is filled: Windows cannot move an open file.
    file: Option<std::fs::File>,
    /// Whether `staged` is moved into place, or is to stay where it is.
    settled: bool,
}

impl PrivateFile {
    /// Make the file for `path`, private and checked with
    /// [`others_can_read`] while it is empty, so no moment exists when its
    /// contents sit in a file someone else may read.
    pub fn beside(path: &Path) -> Result<Self, String> {
        let name = path.file_name().ok_or_else(|| format!("`{}` names no file", path.display()))?.to_string_lossy();
        if path.is_dir() {
            return Err(format!("`{}` is a directory; name a file in it", path.display()));
        }
        let dir = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        let staged = dir.join(format!(".{name}.{}.partial", crate::held_upload::random_name()?));
        let show = staged.display().to_string();
        let file = create_private(&staged).map_err(|e| format!("cannot create `{show}` privately: {e}"))?;
        let made = Self { path: path.to_path_buf(), staged, file: Some(file), settled: false };
        if others_can_read(&made.staged).map_err(|e| format!("cannot check who may read `{show}`: {e}"))? {
            return Err(format!("`{show}` could still be read by other users after it was made private, so it was not kept"));
        }
        Ok(made)
    }

    /// Write `contents` and move the file to its path, replacing any file
    /// there. When only the move fails, the contents are whole and private
    /// in the file beside it: that file stays, and the error names it.
    pub fn put(mut self, contents: &[u8]) -> Result<(), String> {
        self.fill(contents)?;
        self.settled = true;
        std::fs::rename(&self.staged, &self.path).map_err(|e| {
            format!(
                "cannot move the new file into place at `{}`: {e}. What it holds is in `{}`, which only you can read",
                self.path.display(),
                self.staged.display()
            )
        })
    }

    fn fill(&mut self, contents: &[u8]) -> Result<(), String> {
        let mut file = self.file.take().ok_or_else(|| format!("`{}` is already written", self.staged.display()))?;
        file.write_all(contents)
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("cannot write `{}`: {e}", self.staged.display()))
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        // Closed before it is removed, as Windows needs.
        self.file = None;
        if !self.settled {
            let _ = std::fs::remove_file(&self.staged);
        }
    }
}

#[cfg(unix)]
fn create_private(path: &Path) -> Result<std::fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn create_private(path: &Path) -> Result<std::fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    // Shared with no one while it is open: another user who opened it
    // before its access list was set would read what is written later.
    let file = std::fs::OpenOptions::new().write(true).create_new(true).share_mode(0).open(path).map_err(|e| e.to_string())?;
    if let Err(e) = crate::private_windows::restrict_file_to_owner(path) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(file)
}

#[cfg(not(any(unix, windows)))]
fn create_private(path: &Path) -> Result<std::fs::File, String> {
    Err(format!(
        "on this platform Corvid cannot make `{}` private to its owner yet; it writes such files on Linux, macOS and Windows",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_file_with_group_or_other_permission_is_not_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("grant.txt");
        std::fs::write(&file, "corvid_grant").unwrap();
        for (mode, open) in [(0o600, false), (0o400, false), (0o640, true), (0o604, true)] {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(others_can_read(&file).unwrap(), open, "mode {mode:o}");
        }
    }

    /// Runs on every system the private file is written on, Windows
    /// included, where the access list is what makes it private.
    #[test]
    fn a_private_file_is_readable_by_its_owner_only_and_replaces_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tokens.json");
        std::fs::write(&file, "old").unwrap();
        write_private(&file, b"{\"access_token\":\"new\"}").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"access_token\":\"new\"}");
        assert!(!others_can_read(&file).unwrap(), "the written file can be read by others");
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from("tokens.json")], "a staged file was left behind");
    }

    /// Runs on every system, Windows included.
    #[test]
    fn a_new_private_file_is_written_once_and_never_replaces_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("csrf-secret");
        assert!(write_private_new(&file, b"first").unwrap(), "the first copy is written");
        assert!(!others_can_read(&file).unwrap(), "the written file can be read by others");
        assert!(!write_private_new(&file, b"second").unwrap(), "a second copy is not");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "first", "the first copy is kept");
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from("csrf-secret")], "a staged file was left behind");
    }

    fn names_in(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    /// Runs on every system: made, but never written, it leaves nothing,
    /// and a file already at the path is as it was.
    #[test]
    fn a_private_file_never_written_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tokens.json");
        std::fs::write(&file, "old").unwrap();
        drop(PrivateFile::beside(&file).unwrap());
        assert_eq!(names_in(dir.path()), ["tokens.json"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
        let error = PrivateFile::beside(dir.path()).err().expect("a directory is no file");
        assert!(error.contains("is a directory"), "{error}");
    }

    /// Runs on every system: a path that stops being writable after the
    /// file was made does not cost its contents.
    #[test]
    fn contents_that_cannot_be_moved_into_place_are_kept_and_named() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        let made = PrivateFile::beside(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("in the way"), "").unwrap();
        let error = made.put(b"new-pair").unwrap_err();
        let kept = names_in(dir.path()).into_iter().find(|name| name.ends_with(".partial")).expect("the file stays");
        assert!(error.contains(&kept) && !error.contains("new-pair"), "{error}");
        let kept = dir.path().join(kept);
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "new-pair");
        assert!(!others_can_read(&kept).unwrap());
    }

    /// On Windows a file is made first and its access list set after, so
    /// no one may open it between the two.
    #[cfg(windows)]
    #[test]
    fn a_private_file_is_shared_with_no_one_until_it_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let made = PrivateFile::beside(&dir.path().join("tokens.json")).unwrap();
        assert!(std::fs::File::open(&made.staged).is_err(), "another could open it before it was private");
        made.put(b"new").unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("tokens.json")).unwrap(), "new");
    }

    #[test]
    fn a_private_file_in_a_missing_directory_is_refused_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("no-such-dir").join("tokens.json");
        let error = write_private(&file, b"secret").unwrap_err();
        assert!(error.contains("cannot create"), "{error}");
        assert!(!error.contains("secret\""), "{error}");
        assert!(!dir.path().join("no-such-dir").exists());
    }
}
