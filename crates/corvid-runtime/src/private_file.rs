//! A file holding a credential, private to its owner: no group or other
//! permission on Unix, and on Windows no read permission for anyone but
//! its owner, this process's own user, `SYSTEM` and Administrators.
//! `corvid act --token-file` refuses a grant's token file that fails the
//! check, as SSH refuses a key file, and `write_private` writes a file
//! that passes it, on both systems, or refuses to write it.

use std::io::Write;
use std::path::Path;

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
/// read it, replacing any file already there. The file is made private
/// while it is still empty, checked with [`others_can_read`] once written,
/// and only then moved to `path`, so no moment exists when the contents
/// sit in a file someone else may read. Where privacy cannot be set and
/// checked, nothing is written and the error says why.
pub fn write_private(path: &Path, contents: &[u8]) -> Result<(), String> {
    let show = path.display();
    let staged = staged_beside(path)?;
    let result = write_staged(&staged, contents).and_then(|()| {
        std::fs::rename(&staged, path).map_err(|e| format!("cannot move the new file into place at `{show}`: {e}"))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    result
}

/// [`write_private`], except that a file already at `path` is kept: then
/// nothing is written and the answer is `false`. The new file is linked
/// into place, which never replaces one, so when two processes both write
/// a first copy, one of them wins whole, and no reader ever sees a file
/// half written.
pub fn write_private_new(path: &Path, contents: &[u8]) -> Result<bool, String> {
    let show = path.display();
    let staged = staged_beside(path)?;
    let result = write_staged(&staged, contents).and_then(|()| match std::fs::hard_link(&staged, path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(format!("cannot put the new file in place at `{show}`: {e}")),
    });
    let _ = std::fs::remove_file(&staged);
    result
}

/// A new staging file's path in `path`'s own directory, so the move into
/// place stays on one filesystem.
fn staged_beside(path: &Path) -> Result<std::path::PathBuf, String> {
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let name = path.file_name().ok_or_else(|| format!("`{}` names no file", path.display()))?.to_string_lossy();
    Ok(dir.join(format!(".{name}.{}.partial", crate::held_upload::random_name()?)))
}

fn write_staged(staged: &Path, contents: &[u8]) -> Result<(), String> {
    let show = staged.display();
    let mut file = create_private(staged).map_err(|e| format!("cannot create `{show}` privately: {e}"))?;
    file.write_all(contents).and_then(|()| file.sync_all()).map_err(|e| format!("cannot write `{show}`: {e}"))?;
    drop(file);
    if others_can_read(staged).map_err(|e| format!("cannot check who may read `{show}`: {e}"))? {
        return Err(format!("`{show}` could still be read by other users after it was made private, so it was not kept"));
    }
    Ok(())
}

#[cfg(unix)]
fn create_private(path: &Path) -> Result<std::fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn create_private(path: &Path) -> Result<std::fs::File, String> {
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    crate::private_windows::restrict_file_to_owner(path)?;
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
