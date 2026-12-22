//! A directory private to the server's own user: owned by it, and on Unix
//! `0700`, on Windows a protected access list granting that user only
//! (`private_windows`). Files created inside are then the server's alone.

use std::path::Path;

#[cfg(unix)]
pub(crate) fn private_dir(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let show = dir.display();
    if !dir.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| format!("cannot create `{show}` for uploads held on disk: {e}"))?;
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| format!("cannot read `{show}`: {e}"))?;
    if !meta.is_dir() {
        return Err(format!("`{show}` is not a directory, so uploads cannot be held in it privately"));
    }
    let owner = meta.uid();
    let mine = current_uid(dir.parent().unwrap_or(dir))?;
    if owner != mine {
        return Err(format!(
            "`{show}` belongs to another user, so uploads held there would not be private; give the server its own directory"
        ));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("cannot make `{show}` private: {e}"))?;
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn private_dir(dir: &Path) -> Result<(), String> {
    crate::private_windows::private_dir(dir)
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn private_dir(dir: &Path) -> Result<(), String> {
    Err(format!(
        "holding uploads on disk needs a directory the server can prove private, and on this platform it cannot check `{}` yet; remove `disk_over_mb` or serve from Linux, macOS or Windows",
        dir.display()
    ))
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
