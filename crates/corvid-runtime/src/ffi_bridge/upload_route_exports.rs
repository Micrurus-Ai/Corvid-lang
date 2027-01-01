//! A built server's route that takes `body Upload<Format>`.
//!
//! The server hands the runner a line with the request's media type, which
//! names the parts' boundary, and then the body as it arrives. The runner
//! reads it with `corvid_runtime::upload_reading::read_upload`, the reader
//! `corvid serve` calls, under the policy codegen wrote into the route's
//! table: the same file is accepted, and the same requests are refused with
//! the same answers. An accepted file becomes the record native code holds
//! an upload as (`corvid_types::UPLOAD_FIELDS`), written as the public JSON
//! the body's decode plan reads, its content as canonical base64url text.
//!
//! A file past the route's `disk_over_mb` is held on disk, in the private
//! directory `corvid serve` keeps under the same rules
//! (`crate::held_upload`). A runner serves one request, so it holds at
//! most one such file, here, for its run ([`held`]). The record's content
//! is then empty, a held file never being empty, and `bytes()` and
//! `text()` read the file only when called (`ffi_bridge::bytes`); a trace
//! records the SHA-256 computed while it was written. The file and its
//! directory are removed when the run ends, however it ends.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::held_upload::{HeldUpload, UploadDir};
use crate::upload_reading::{read_upload, UploadContent, UploadPolicy};

/// This run's directory for a held upload and the file held in it, kept
/// until the run ends.
static HELD_DIR: OnceLock<UploadDir> = OnceLock::new();
static HELD: OnceLock<HeldUpload> = OnceLock::new();

/// The upload this run holds on disk, when it holds one.
pub(super) fn held() -> Option<&'static HeldUpload> {
    HELD.get()
}

extern "C" {
    /// The C runtime's hook for the end of a process, which a run's
    /// `std::process::exit` reaches; present on every platform Corvid
    /// builds for.
    fn atexit(callback: extern "C" fn()) -> i32;
}

/// Remove the held file and its directory when the run ends: statics are
/// never dropped, and a run ends with `std::process::exit`.
extern "C" fn remove_held_at_exit() {
    if let Some(file) = HELD.get().filter(|file| file.owns_file()) {
        let _ = std::fs::remove_file(file.path());
    }
    if let Some(dir) = HELD_DIR.get() {
        let _ = std::fs::remove_dir_all(dir.path());
    }
}

/// This run's private directory for a held upload, opened as `corvid
/// serve` opens its own; a directory that cannot be made private stops
/// the run, as it stops serve from starting.
fn held_dir() -> &'static UploadDir {
    if let Some(dir) = HELD_DIR.get() {
        return dir;
    }
    let data_dir = crate::data_dir::from_environment().unwrap_or_else(|error| super::route_runner_exports::stop(error));
    let dir = UploadDir::base(data_dir.as_deref())
        .and_then(|base| UploadDir::open(&base))
        .unwrap_or_else(|problem| super::route_runner_exports::stop(format!("this server holds large uploads on disk (`disk_over_mb`), but {problem}")));
    let dir = HELD_DIR.get_or_init(|| dir);
    // SAFETY: registers a plain function with the C runtime.
    unsafe { atexit(remove_held_at_exit) };
    dir
}

/// Hold, for an approved run, the file its upload was kept in, checked:
/// the upload's content stands for it as for a file held on arrival, and
/// is read only when the program asks for it. The held store, not this
/// run, deletes it.
pub(super) fn hold_kept(file: crate::kept_uploads::KeptFile) {
    if HELD.set(HeldUpload::kept(file)).is_err() {
        super::route_runner_exports::stop("internal compiler error: an approved run holds two uploads".into());
    }
}

/// Whether a directory for held uploads can be opened, for the server's
/// check before it listens (`CORVID_HELD_UPLOADS_CHECK`): ends the run.
pub(super) fn check_when_asked() {
    if std::env::var(HELD_UPLOADS_CHECK_ENV).ok().as_deref() != Some("1") {
        return;
    }
    super::state::not_a_run();
    held_dir();
    super::process_end::end_process(0)
}

/// The environment variable that asks the runner whether it can hold an
/// upload on disk.
pub const HELD_UPLOADS_CHECK_ENV: &str = "CORVID_HELD_UPLOADS_CHECK";

/// What a route's table says of its upload.
#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct UploadEntry {
    /// The format tag, named in a refusal.
    format: Option<String>,
    max_bytes: u64,
    accepted_mime: Vec<String>,
    /// `disk_over_mb`: a file past this size is held on disk.
    #[serde(default)]
    disk_over_bytes: Option<u64>,
}

/// Read the request's upload from standard input, or answer its refusal
/// as `corvid serve` does and end the run. Returns the upload's record as
/// public JSON.
pub(super) fn upload_json(entry: &UploadEntry) -> Value {
    use std::io::{BufRead, Read};
    let mut media_type = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut media_type)
        .unwrap_or_else(|error| super::route_runner_exports::stop(format!("the request's media type could not be read: {error}")));
    let chunks = std::iter::from_fn(|| {
        let mut chunk = vec![0; 64 * 1024];
        match std::io::stdin().read(&mut chunk) {
            Ok(0) => None,
            Ok(read) => {
                chunk.truncate(read);
                Some(Ok::<_, std::io::Error>(bytes::Bytes::from(chunk)))
            }
            Err(error) => Some(Err(error)),
        }
    });
    let policy = UploadPolicy { max_bytes: entry.max_bytes, accepted_mime: entry.accepted_mime.clone(), disk_over_bytes: entry.disk_over_bytes };
    let dir = entry.disk_over_bytes.map(|_| held_dir());
    let read = read_upload(media_type.trim_end(), futures::stream::iter(chunks), entry.format.as_deref(), &policy, dir);
    let received = match super::wait(&super::tokio_handle::tokio_handle(), read) {
        Ok(received) => received,
        Err(refusal) if refusal.status == 400 => super::route_runner_exports::answer_refused(&refusal.body()),
        // A file that could not be stored is answered with its own status
        // and body, as `corvid serve` answers it.
        Err(refusal) => {
            if let Some(cause) = &refusal.cause {
                say!("corvid: an upload could not be stored: {cause}");
            }
            super::route_runner_exports::answer_envelope(refusal.status, refusal.body())
        }
    };
    let content = match received.content {
        UploadContent::Bytes(content) => content.to_base64_url(),
        UploadContent::Held(file) => {
            let _ = HELD.set(file);
            String::new()
        }
    };
    let [filename, content_type, size, bytes] = corvid_types::UPLOAD_FIELDS;
    json!({
        filename: received.filename,
        content_type: received.content_type,
        size: received.size,
        bytes: content,
    })
}
