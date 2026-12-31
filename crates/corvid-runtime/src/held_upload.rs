//! Uploads held on disk (large uploads held on disk, U2).
//!
//! A route declared `@upload(..., disk_over_mb: N)` holds a file larger
//! than N MB in a private temporary file instead of memory, so memory per
//! request is bounded by the threshold, not the maximum. Writing a
//! person's file to disk is a privacy choice the source makes; without
//! `disk_over_mb` nothing reaches this module.
//!
//! The rules the files keep:
//!
//! - **Private.** The directory is the server's own: on Unix created
//!   with mode `0700`, owned by the server's user, and refused when it is
//!   not (another user's, or readable by others). On Windows it must be
//!   owned by the server's user and gets a protected access list granting
//!   that user only, which every file inside inherits
//!   (`private_dir`). Each file is `0600` on Unix and named at
//!   random, never with the person's filename. On a platform where the
//!   server cannot prove a directory private, holding a file on disk
//!   refuses to start rather than assume.
//! - **Short-lived.** A file is deleted when the last value holding it is
//!   dropped, which for a request is when it ends, whether it succeeded,
//!   failed or was cancelled. A file being written is deleted if writing
//!   stops. Each server holds a lock on its own directory, and at start
//!   removes the directories whose server is gone, so a crash leaves
//!   nothing behind for long and two servers sharing a data directory
//!   never delete each other's files.
//! - **Read once.** The SHA-256 a trace records is computed while the
//!   file is written, so a large file is never read again to digest it.

use crate::process_lock::CannotHold;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const LOCK_FILE: &str = ".lock";

/// What the directory keeps, as its errors name it.
const HELD: &str = "uploads held on disk";

/// This server's private directory for held uploads.
#[derive(Debug)]
pub struct UploadDir {
    dir: PathBuf,
    /// Held for the server's life: the sweep of another server skips a
    /// directory whose lock is held.
    _lock: File,
}

impl UploadDir {
    /// Open this server's directory under `base`, made private, after
    /// removing the directories of servers that are gone. `base` is
    /// `CORVID_SERVE_DATA_DIR/uploads` when a data directory is
    /// configured, otherwise a per-user directory under the system's
    /// temporary directory ([`UploadDir::default_base`]).
    pub fn open(base: &Path) -> Result<Self, String> {
        crate::private_dir::make(base, HELD)?;
        sweep(base, std::time::SystemTime::now());
        let dir = base.join(random_name()?);
        crate::private_dir::make(&dir, HELD)?;
        let lock = crate::process_lock::hold(&dir.join(LOCK_FILE)).map_err(|e| match e {
            CannotHold::Create(e) => format!("cannot create `{}`: {e}", dir.join(LOCK_FILE).display()),
            CannotHold::Lock(e) => format!("cannot lock `{}`: {e}", dir.display()),
        })?;
        Ok(UploadDir { dir, _lock: lock })
    }

    /// Where a server keeps its held uploads: `uploads` under its data
    /// directory, or [`UploadDir::default_base`] without one. Both servers
    /// ask here, so a built server's runners and `corvid serve` keep them
    /// in the same place under the same rules.
    pub fn base(data_dir: Option<&Path>) -> Result<PathBuf, String> {
        match data_dir {
            Some(dir) => Ok(dir.join("uploads")),
            None => Self::default_base(),
        }
    }

    /// The base used without a data directory: a per-user directory
    /// under the system's temporary directory, so users never share one.
    pub fn default_base() -> Result<PathBuf, String> {
        let temp = std::env::temp_dir();
        Ok(temp.join(format!("corvid-uploads-{}", current_user_tag(&temp)?)))
    }

    /// The directory this server's files are written in.
    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// A new file to write one upload into.
    pub fn writer(&self) -> io::Result<HeldUploadWriter> {
        let path = self.dir.join(format!("{}.upload", random_name().map_err(io::Error::other)?));
        let file = private_file(&path)?;
        Ok(HeldUploadWriter { file: Some(file), path, hasher: Sha256::new(), size: 0 })
    }
}

impl Drop for UploadDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// An upload being written. Dropped before [`HeldUploadWriter::finish`],
/// its file is deleted, so a refused or cancelled upload leaves nothing.
#[derive(Debug)]
pub struct HeldUploadWriter {
    file: Option<File>,
    path: PathBuf,
    hasher: Sha256,
    size: u64,
}

impl HeldUploadWriter {
    pub fn write(&mut self, chunk: &[u8]) -> io::Result<()> {
        let file = self.file.as_mut().ok_or_else(|| io::Error::other("the upload is already finished"))?;
        file.write_all(chunk)?;
        self.hasher.update(chunk);
        self.size += chunk.len() as u64;
        Ok(())
    }

    /// The bytes written so far.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The finished upload, which owns its file from here on.
    pub fn finish(mut self) -> io::Result<HeldUpload> {
        let mut file = self.file.take().ok_or_else(|| io::Error::other("the upload is already finished"))?;
        file.flush()?;
        drop(file);
        let sha256_hex = corvid_hex::encode(&std::mem::take(&mut self.hasher).finalize());
        Ok(HeldUpload { path: std::mem::take(&mut self.path), size: self.size, sha256_hex, owns_file: true })
    }
}

impl Drop for HeldUploadWriter {
    fn drop(&mut self) {
        if self.file.take().is_some() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// A finished upload held on disk. Its file is deleted when the last
/// reference drops, unless it is a file kept for approval, which the held
/// store owns ([`HeldUpload::kept`]).
pub struct HeldUpload {
    path: PathBuf,
    size: u64,
    sha256_hex: String,
    owns_file: bool,
}

impl HeldUpload {
    /// A file kept for an approval (`crate::kept_uploads`), whose SHA-256
    /// was checked, for an approved run to read. The held store deletes it
    /// when the decision is final, so dropping this leaves it.
    pub fn kept(file: crate::kept_uploads::KeptFile) -> Self {
        HeldUpload { path: file.path, size: file.size, sha256_hex: file.sha256, owns_file: false }
    }

    /// Whether the file goes when this does.
    pub fn owns_file(&self) -> bool {
        self.owns_file
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// The SHA-256 of the content, computed while it was written.
    pub fn sha256_hex(&self) -> &str {
        &self.sha256_hex
    }

    /// The content, or the sentence both tiers stop with when it cannot
    /// be read.
    pub fn content(&self) -> Result<Vec<u8>, String> {
        self.read().map_err(|e| format!("the upload held on disk could not be read: {e}"))
    }

    /// The content, read into memory because the program asked for it.
    pub fn read(&self) -> io::Result<Vec<u8>> {
        let mut content = Vec::with_capacity(usize::try_from(self.size).unwrap_or(0));
        File::open(&self.path)?.read_to_end(&mut content)?;
        Ok(content)
    }

    /// The file, for a caller that streams it instead of reading it whole.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Never prints the path: it names nothing the person sent, but a log
/// line has no use for it either.
impl std::fmt::Debug for HeldUpload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldUpload").field("size", &self.size).finish()
    }
}

impl Drop for HeldUpload {
    fn drop(&mut self) {
        if !self.owns_file {
            return;
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// How long a directory whose lock is free stays before a sweep removes
/// it. A server makes its directory, then takes its lock: in between, the
/// directory has no lock that is held, and another server's sweep must not
/// take it for a gone server's. A live server holds its lock for its
/// whole life, so only the moment of making it needs the wait.
const SWEEP_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// Remove the directories under `base` whose server is gone: one whose
/// lock can be taken, or that has no lock file at all, and that has not
/// changed for [`SWEEP_AFTER`] before `now`. A directory whose age cannot
/// be read is kept.
fn sweep(base: &Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let settled = entry.metadata().and_then(|meta| meta.modified()).is_ok_and(|changed| changed + SWEEP_AFTER <= now);
        if settled && crate::process_lock::is_free(&dir.join(LOCK_FILE)) {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

pub(crate) fn random_name() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    corvid_crypto::fill_random(&mut bytes).map_err(|e| format!("cannot draw a random file name: {e}"))?;
    Ok(corvid_hex::encode(&bytes))
}

#[cfg(unix)]
pub(crate) fn private_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

#[cfg(not(unix))]
pub(crate) fn private_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// The part of the shared temporary directory's name that keeps one
/// user's uploads apart from another's. It is a short digest of who the
/// user is, not the user id or name itself: the path can appear in a
/// start-up error a server logs, and a log should not say which account
/// a server runs as.
fn current_user_tag(temp: &Path) -> Result<String, String> {
    Ok(user_tag(&current_user(temp)?))
}

fn user_tag(user: &str) -> String {
    corvid_hex::encode_prefix(&Sha256::digest(user.as_bytes()), 16)
}

#[cfg(unix)]
fn current_user(temp: &Path) -> Result<String, String> {
    crate::private_dir::current_uid(temp).map(|uid| uid.to_string())
}

#[cfg(not(unix))]
fn current_user(_temp: &Path) -> Result<String, String> {
    Ok(std::env::var("USERNAME").unwrap_or_else(|_| "user".into()))
}

#[cfg(test)]
mod user_tag_tests {
    use super::*;

    #[test]
    fn the_shared_uploads_directory_is_named_without_the_user() {
        let temp = std::env::temp_dir();
        let user = current_user(&temp).unwrap();
        let base = UploadDir::default_base().unwrap();
        let name = base.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("corvid-uploads-"), "{name}");
        // Compared, never printed: a failing test must not write the
        // user's id or name either.
        let named_for_the_user = name == format!("corvid-uploads-{user}");
        assert!(!named_for_the_user, "the directory is named for the user's id or name itself");
        assert_eq!(name, format!("corvid-uploads-{}", user_tag(&user)), "one user, one directory");
        assert_ne!(user_tag("1000"), user_tag("1001"), "two users never share a directory");
        assert_eq!(user_tag("1000").len(), 16);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_held_upload_is_private_digested_once_and_deleted_when_dropped() {
        let base = tempfile::tempdir().unwrap();
        let dir = UploadDir::open(&base.path().join("uploads")).unwrap();
        assert_eq!(mode(dir.path()), 0o700);
        let mut writer = dir.writer().unwrap();
        writer.write(b"hello ").unwrap();
        writer.write(b"world").unwrap();
        let held = writer.finish().unwrap();
        assert_eq!(mode(held.path()), 0o600);
        assert_eq!(held.size(), 11);
        assert_eq!(held.read().unwrap(), b"hello world");
        assert_eq!(held.sha256_hex(), corvid_crypto::sha256(&corvid_crypto::Bytes::new(b"hello world")).to_hex());
        let path = held.path().to_path_buf();
        drop(held);
        assert!(!path.exists(), "the file is gone with its last reference");
    }

    #[test]
    fn an_unfinished_upload_leaves_no_file() {
        let base = tempfile::tempdir().unwrap();
        let dir = UploadDir::open(&base.path().join("uploads")).unwrap();
        let mut writer = dir.writer().unwrap();
        writer.write(b"half a file").unwrap();
        let path = writer.path.clone();
        drop(writer);
        assert!(!path.exists());
    }

    #[test]
    fn start_removes_a_gone_servers_files_but_never_a_running_ones() {
        let base = tempfile::tempdir().unwrap();
        let uploads = base.path().join("uploads");
        let running = UploadDir::open(&uploads).unwrap();
        let crashed = uploads.join("crashed");
        std::fs::create_dir_all(&crashed).unwrap();
        std::fs::write(crashed.join("left.upload"), b"from a crash").unwrap();
        let next = UploadDir::open(&uploads).unwrap();
        assert!(crashed.exists(), "a directory just changed is left for a while");
        sweep(&uploads, std::time::SystemTime::now() + SWEEP_AFTER);
        assert!(!crashed.exists(), "a directory with no live server is swept once it has settled");
        assert!(running.path().exists() && next.path().exists(), "a running server's directory is kept");
        let gone = running.path().to_path_buf();
        drop(running);
        assert!(!gone.exists(), "a server removes its own directory when it stops");
    }

    #[test]
    fn start_leaves_a_directory_another_server_is_still_making() {
        let base = tempfile::tempdir().unwrap();
        let uploads = base.path().join("uploads");
        // Another runner has made its directory and written a file, and
        // has not yet taken the directory's lock.
        let making = uploads.join("making");
        std::fs::create_dir_all(&making).unwrap();
        std::fs::write(making.join("arriving.upload"), b"a file arriving").unwrap();
        let _next = UploadDir::open(&uploads).unwrap();
        assert!(making.join("arriving.upload").exists(), "a directory just made is not swept");
    }

    #[test]
    fn a_directory_open_to_others_is_made_private() {
        let base = tempfile::tempdir().unwrap();
        let uploads = base.path().join("uploads");
        std::fs::create_dir_all(&uploads).unwrap();
        std::fs::set_permissions(&uploads, std::fs::Permissions::from_mode(0o777)).unwrap();
        UploadDir::open(&uploads).unwrap();
        assert_eq!(mode(&uploads), 0o700);
    }
}
