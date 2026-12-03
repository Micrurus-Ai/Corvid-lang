//! Whether a file holding a credential is private to its owner: no group or
//! other permission on Unix, and on Windows no read permission for anyone
//! but its owner, this process's own user, `SYSTEM` and Administrators.
//! `corvid act --token-file` refuses a grant's token file that fails it,
//! as SSH refuses a key file.

use std::path::Path;

/// Whether someone other than the file's owner (and the system and its
/// administrators, who can read anything) may read `path`.
pub fn others_can_read(path: &Path) -> Result<bool, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        Ok(meta.permissions().mode() & 0o077 != 0)
    }
    #[cfg(windows)]
    {
        crate::held_upload::windows_private::others_can_read(path)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Err("this platform has no file permissions Corvid can check".into())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_file_with_group_or_other_permission_is_not_private() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("grant.txt");
        std::fs::write(&file, "corvid_grant").unwrap();
        for (mode, open) in [(0o600, false), (0o400, false), (0o640, true), (0o604, true)] {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(others_can_read(&file).unwrap(), open, "mode {mode:o}");
        }
    }
}
