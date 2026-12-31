//! A directory private to the server's own user, the directory form of
//! [`crate::private_file`]: owned by that user, and on Unix `0700`, on
//! Windows a protected access list granting that user only
//! (`private_windows`), which every file and directory created inside
//! inherits. Held uploads, a `traces:` block's directory and anything else
//! that keeps what people sent on disk are opened through [`make`], so
//! each is as private on Windows as on Unix.

use std::path::Path;

/// Make `dir` the server's own private directory, creating it and any
/// missing parents if needed, or say why it cannot be. `kept` names what
/// the directory keeps ("uploads held on disk", "traces"), for the errors.
///
/// Refused: a path that is not a directory (a symbolic link included), a
/// directory another user owns, and a platform where privacy cannot be
/// set and checked. Nothing falls back to a directory others may read.
pub fn make(dir: &Path, kept: &str) -> Result<(), String> {
    make_on_this_system(dir, kept)
}

/// Whether a user other than the server's own (an administrator aside)
/// may read `path`: on Unix, any group or other permission; on Windows, an
/// access entry that lets another user read it. What [`make`] checks, for
/// a test or an operator to check the same way on every platform.
pub fn others_can_read(path: &Path) -> Result<bool, String> {
    others_can_read_on_this_system(path)
}

#[cfg(unix)]
fn others_can_read_on_this_system(path: &Path) -> Result<bool, String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    Ok(meta.permissions().mode() & 0o077 != 0)
}

#[cfg(windows)]
fn others_can_read_on_this_system(path: &Path) -> Result<bool, String> {
    crate::private_windows::others_can_read(path)
}

#[cfg(not(any(unix, windows)))]
fn others_can_read_on_this_system(path: &Path) -> Result<bool, String> {
    Err(format!("Corvid cannot yet tell who may read `{}` on this platform", path.display()))
}

#[cfg(unix)]
fn make_on_this_system(dir: &Path, kept: &str) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let show = dir.display();
    if !dir.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| format!("cannot create `{show}` for {kept}: {e}"))?;
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| format!("cannot read `{show}`: {e}"))?;
    if !meta.is_dir() {
        return Err(not_a_directory(dir, kept));
    }
    let owner = meta.uid();
    // Asked in the directory itself: its parent need not be writable, as
    // when it is a volume mounted into a container whose disk is read-only.
    let mine = match current_uid(dir) {
        Ok(uid) => uid,
        // Only a directory's owner may change its mode, so one that lets
        // us is ours, and was closed to writing.
        Err(_) => match std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)) {
            Ok(()) => current_uid(dir)?,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Err(another_users(dir, kept)),
            Err(e) => return Err(format!("cannot write in `{show}`, so {kept} cannot be kept there: {e}")),
        },
    };
    if owner != mine {
        return Err(another_users(dir, kept));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("cannot make `{show}` private: {e}"))?;
    }
    Ok(())
}

#[cfg(windows)]
fn make_on_this_system(dir: &Path, kept: &str) -> Result<(), String> {
    crate::private_windows::private_dir(dir, kept)
}

#[cfg(not(any(unix, windows)))]
fn make_on_this_system(dir: &Path, kept: &str) -> Result<(), String> {
    Err(format!(
        "Corvid cannot yet prove `{}` private on this platform, so it keeps no {kept} there; serve from Linux, macOS or Windows",
        dir.display()
    ))
}

/// The refusal for a path that is not a directory, on every system.
pub(crate) fn not_a_directory(dir: &Path, kept: &str) -> String {
    format!(
        "`{}` is not a directory, so {kept} cannot be kept in it privately; name a directory (not a link to one)",
        dir.display()
    )
}

/// The refusal for a directory another user owns, on every system.
pub(crate) fn another_users(dir: &Path, kept: &str) -> String {
    format!(
        "`{}` belongs to another user, so {kept} kept there would not be private; give the server its own directory",
        dir.display()
    )
}

/// The server's own user id: the owner of a file it creates. Std has no
/// call for the effective user id, and a file the process just made
/// cannot be owned by anyone else.
#[cfg(unix)]
pub(crate) fn current_uid(writable: &Path) -> Result<u32, String> {
    use std::os::unix::fs::MetadataExt;
    let probe = writable.join(format!(".corvid-probe-{}", crate::held_upload::random_name()?));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|e| format!("cannot create a file in `{}`: {e}", writable.display()))?;
    let uid = file.metadata().map(|m| m.uid());
    drop(file);
    let _ = std::fs::remove_file(&probe);
    uid.map_err(|e| format!("cannot read `{}`: {e}", probe.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::private_file::others_can_read;

    /// Runs on every system a server keeps a private directory on, Windows
    /// included, where the access list is what makes it private.
    #[test]
    fn a_new_private_directory_and_the_files_in_it_are_readable_by_their_owner_only() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("kept").join("inside");
        make(&dir, "traces").expect("a directory the server creates is made private");
        assert!(!others_can_read(&dir).unwrap(), "the new directory can be read by others");
        let file = dir.join("run.jsonl");
        std::fs::write(&file, b"{}").unwrap();
        // On Unix a file's own mode decides; on Windows it inherits the
        // directory's one entry.
        #[cfg(windows)]
        assert!(!others_can_read(&file).unwrap(), "a file made inside can be read by others");
        make(&dir, "traces").expect("making it private again is harmless");
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_directory_others_can_read_is_made_private() {
        use std::os::unix::fs::PermissionsExt;
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("traces");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(others_can_read(&dir).unwrap());
        make(&dir, "traces").unwrap();
        assert!(!others_can_read(&dir).unwrap(), "the directory was left readable");
    }

    /// A user other than root must run this for it to show anything: root
    /// may write anywhere.
    #[cfg(unix)]
    #[test]
    fn a_directory_whose_parent_cannot_be_written_is_made_private() {
        use std::os::unix::fs::PermissionsExt;
        let set = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        let base = tempfile::tempdir().unwrap();
        for mode in [0o700, 0o755, 0o555] {
            let dir = base.path().join(format!("traces-{mode:o}"));
            std::fs::create_dir(&dir).unwrap();
            set(&dir, mode);
            set(base.path(), 0o555);
            let made = make(&dir, "traces");
            set(base.path(), 0o700);
            made.unwrap_or_else(|e| panic!("{mode:o}: {e}"));
            assert!(!others_can_read(&dir).unwrap(), "{mode:o}");
            std::fs::write(dir.join("run.jsonl"), b"{}").expect("a trace can be kept in it");
            let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
            assert_eq!(names, ["run.jsonl"], "nothing else is left in it");
        }
    }

    /// Run by a user other than root, whose directory `/` is.
    #[cfg(unix)]
    #[test]
    fn a_directory_of_another_user_is_refused() {
        if current_uid(&std::env::temp_dir()).unwrap() != 0 {
            let refused = make(Path::new("/"), "traces").unwrap_err();
            assert!(refused.contains("belongs to another user"), "{refused}");
        }
    }

    #[test]
    fn a_file_where_the_directory_should_be_is_refused_by_what_it_keeps() {
        let base = tempfile::tempdir().unwrap();
        let not_a_dir = base.path().join("traces");
        std::fs::write(&not_a_dir, b"").unwrap();
        let refused = make(&not_a_dir, "traces").unwrap_err();
        assert!(refused.contains("is not a directory, so traces cannot be kept"), "{refused}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_directory_is_refused() {
        let base = tempfile::tempdir().unwrap();
        let real = base.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = base.path().join("traces");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let refused = make(&link, "traces").unwrap_err();
        assert!(refused.contains("not a link to one"), "{refused}");
    }
}
