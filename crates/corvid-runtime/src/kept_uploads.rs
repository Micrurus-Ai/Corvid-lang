//! The files a held request names (`kept_uploads/` beside
//! `held_requests.sqlite`), so an approval can hold an upload without
//! holding its bytes (`docs/proposals/an-approval-holds-an-upload-by-its-checksum.md`).
//!
//! A held upload is its recording form (the name, media type and size of
//! its record, and its SHA-256, as `corvid_public_json::encode` writes an
//! upload a trace records) plus `kept`, the file's random name here:
//!
//! ```json
//! {"filename": "claim.pdf", "content_type": "application/pdf", "size": 1843921,
//!  "sha256": "9f2c…", "kept": "5f1c…"}
//! ```
//!
//! The rules the files keep:
//!
//! - **Private.** The folder is the server's own, through
//!   [`crate::private_dir`], and each file is `0600` on Unix and named at
//!   random, never with the person's filename.
//! - **The same bytes or no run.** A held upload is read back only after
//!   its file's SHA-256 is checked against the held one; a missing or
//!   changed file is refused with [`GONE_OR_CHANGED`].
//! - **Owned by the held store.** The store deletes a file once no held
//!   request names it (`crate::held_requests`), and at start removes a file
//!   no request names that is older than [`SWEEP_GRACE`]: a file is kept
//!   before the row naming it is written, so the grace spares a file
//!   another server sharing the directory is about to name.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// The folder beside the held store.
pub const KEPT_DIR: &str = "kept_uploads";

/// What the folder keeps, as its errors name it.
const KEPT: &str = "uploads held for approval";

/// The key a held upload names its kept file by.
pub const KEPT_KEY: &str = "kept";

/// The key of a held upload's SHA-256, as the recording form writes it.
pub const SHA256_KEY: &str = "sha256";

/// Why an approved run did not go ahead on a held upload.
pub const GONE_OR_CHANGED: &str = "the file this request was held with is gone or changed";

/// How old a file no held request names must be before the start sweep
/// removes it.
pub const SWEEP_GRACE: Duration = Duration::from_secs(60 * 60);

/// What a held upload's content is kept from.
pub enum Content<'a> {
    /// An upload in memory, written to a new kept file.
    Bytes(&'a [u8]),
    /// An upload already held on disk, with the SHA-256 computed while it
    /// was received: moved in, or copied when it is on another file system.
    File { path: &'a Path, sha256: &'a str },
}

/// A kept file, checked, for the approved run to read.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeptFile {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// The kept-uploads folder of a data directory.
pub struct KeptUploads {
    dir: PathBuf,
}

impl KeptUploads {
    /// The folder beside the held store in `data_dir`, made private, or
    /// why it cannot be.
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        let dir = data_dir.join(KEPT_DIR);
        crate::private_dir::make(&dir, KEPT)?;
        Ok(Self { dir })
    }

    /// The folder in `data_dir`, for removing what is there, without
    /// making it: a directory with no folder has nothing kept.
    pub(crate) fn existing(data_dir: &Path) -> Option<Self> {
        let dir = data_dir.join(KEPT_DIR);
        dir.is_dir().then_some(Self { dir })
    }

    /// Keep `content`, the content of the upload whose record is `record`
    /// (its public JSON, `corvid_types::UPLOAD_FIELDS`), and give the
    /// upload's held form.
    pub fn keep(&self, record: &Value, content: Content<'_>) -> Result<Value, String> {
        let name = crate::held_upload::random_name()?;
        let path = self.dir.join(&name);
        let sha256 = match content {
            Content::Bytes(bytes) => {
                let mut file = crate::held_upload::private_file(&path).map_err(|e| self.cannot("write", e))?;
                if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
                    let _ = std::fs::remove_file(&path);
                    return Err(self.cannot("write", e));
                }
                corvid_hex::encode(&Sha256::digest(bytes))
            }
            Content::File { path: held, sha256 } => {
                if std::fs::rename(held, &path).is_err() {
                    copy_private(held, &path).map_err(|e| {
                        let _ = std::fs::remove_file(&path);
                        self.cannot("copy into", e)
                    })?;
                }
                sha256.to_string()
            }
        };
        held_form(record, &sha256, &name)
    }

    /// The record an approved run reads the held upload `held` as, its
    /// content standing for the kept file, and that file, once its
    /// SHA-256 is the held one. A missing or changed file, or a held form
    /// that does not name one, is [`GONE_OR_CHANGED`].
    pub fn read_back(&self, held: &Value) -> Result<(Value, KeptFile), String> {
        let (name, sha256) = kept_of(held).ok_or_else(|| GONE_OR_CHANGED.to_string())?;
        let path = self.dir.join(name);
        let (size, found) = digest_of(&path).map_err(|_| GONE_OR_CHANGED.to_string())?;
        if found != sha256 {
            return Err(GONE_OR_CHANGED.to_string());
        }
        Ok((run_record(held), KeptFile { path, size, sha256: found }))
    }

    /// Delete the kept file `name`.
    pub(crate) fn delete(&self, name: &str) {
        if is_kept_name(name) {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
    }

    /// The names of the kept files written longer than `grace` ago.
    pub(crate) fn older_than(&self, grace: Duration) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let now = SystemTime::now();
        entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter(|entry| {
                entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|written| now.duration_since(written).is_ok_and(|age| age > grace))
            })
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| is_kept_name(name))
            .collect()
    }

    fn cannot(&self, doing: &str, error: io::Error) -> String {
        format!("cannot {doing} `{}`: {error}", self.dir.display())
    }
}

/// The held `arguments` as an approved run is given them, each held
/// upload read back from its kept file once its SHA-256 is the held one,
/// with the kept files in order. Arguments that are not uploads are as
/// they were held. A missing or changed file is [`GONE_OR_CHANGED`].
pub fn read_back_all(data_dir: &Path, arguments: Vec<Value>) -> Result<(Vec<Value>, Vec<KeptFile>), String> {
    if !arguments.iter().any(|argument| kept_name(argument).is_some()) {
        return Ok((arguments, Vec::new()));
    }
    let kept = KeptUploads::existing(data_dir).ok_or_else(|| GONE_OR_CHANGED.to_string())?;
    let mut files = Vec::new();
    let arguments = arguments
        .into_iter()
        .map(|argument| {
            if kept_name(&argument).is_none() {
                return Ok(argument);
            }
            let (record, file) = kept.read_back(&argument)?;
            files.push(file);
            Ok(record)
        })
        .collect::<Result<_, String>>()?;
    Ok((arguments, files))
}

/// A held argument as a check that it still reads decodes it: a held
/// upload as the record the run is given, its file not read.
pub fn as_run_argument(held: &Value) -> Value {
    if kept_name(held).is_some() { run_record(held) } else { held.clone() }
}

/// The kept file a held argument names, when it is a held upload.
pub fn kept_name(held: &Value) -> Option<&str> {
    kept_of(held).map(|(name, _)| name)
}

/// The record an approved run's handler is given for the held upload
/// `held`, before its file is checked: what a check that the held
/// arguments still read decodes. Its content is empty, standing for the
/// kept file the run reads only when the program asks for it.
pub fn run_record(held: &Value) -> Value {
    let [filename, content_type, size, bytes] = corvid_types::UPLOAD_FIELDS;
    let mut record = Map::new();
    for field in [filename, content_type, size] {
        record.insert(field.to_string(), held.get(field).cloned().unwrap_or(Value::Null));
    }
    record.insert(bytes.to_string(), Value::String(String::new()));
    Value::Object(record)
}

/// The recording form of the upload `record` with `sha256`: the first
/// three fields of the record, then the digest, as
/// `corvid_public_json::encode` writes an upload a trace records. A held
/// upload is this with its kept name, and a held request's identity names
/// an upload by this (`crate::queue_approver::request_identity`), so the
/// two never disagree.
pub fn recording_form(record: &Value, sha256: &str) -> Result<Value, String> {
    let [filename, content_type, size, _] = corvid_types::UPLOAD_FIELDS;
    let mut form = Map::new();
    for field in [filename, content_type, size] {
        let value = record.get(field).ok_or_else(|| format!("an upload's record has no `{field}`"))?;
        form.insert(field.to_string(), value.clone());
    }
    form.insert(SHA256_KEY.to_string(), Value::String(sha256.to_string()));
    Ok(Value::Object(form))
}

/// The held form of the upload `record` with `sha256`, kept as `name`:
/// its recording form and the name.
fn held_form(record: &Value, sha256: &str, name: &str) -> Result<Value, String> {
    let mut held = recording_form(record, sha256)?;
    if let Value::Object(fields) = &mut held {
        fields.insert(KEPT_KEY.to_string(), Value::String(name.to_string()));
    }
    Ok(held)
}

fn kept_of(held: &Value) -> Option<(&str, &str)> {
    let name = held.get(KEPT_KEY)?.as_str().filter(|name| is_kept_name(name))?;
    let sha256 = held.get(SHA256_KEY)?.as_str()?;
    Some((name, sha256))
}

/// A name [`crate::held_upload::random_name`] draws: never a path, so a
/// held row can never point outside the folder.
fn is_kept_name(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn copy_private(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = File::open(from)?;
    let mut kept = crate::held_upload::private_file(to)?;
    io::copy(&mut source, &mut kept)?;
    kept.sync_all()?;
    let _ = std::fs::remove_file(from);
    Ok(())
}

fn digest_of(path: &Path) -> io::Result<(u64, String)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; 64 * 1024];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        size += read as u64;
    }
    Ok((size, corvid_hex::encode(&hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn record() -> Value {
        json!({ "filename": "claim.pdf", "content_type": "application/pdf", "size": 5, "bytes": "aGVsbG8" })
    }

    #[test]
    fn an_upload_in_memory_is_kept_private_and_read_back_by_its_checksum() {
        let data = tempfile::tempdir().unwrap();
        let kept = KeptUploads::open(data.path()).unwrap();
        let held = kept.keep(&record(), Content::Bytes(b"hello")).unwrap();
        assert_eq!(held["filename"], "claim.pdf");
        assert_eq!(held["size"], 5);
        assert_eq!(held["sha256"], "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
        assert!(held.get("bytes").is_none(), "the bytes are never held");
        let name = kept_name(&held).unwrap();
        assert!(!crate::private_dir::others_can_read(&data.path().join(KEPT_DIR)).unwrap());
        assert!(!crate::private_dir::others_can_read(&data.path().join(KEPT_DIR).join(name)).unwrap());
        let (run, file) = kept.read_back(&held).unwrap();
        assert_eq!(run, json!({ "filename": "claim.pdf", "content_type": "application/pdf", "size": 5, "bytes": "" }));
        assert_eq!(std::fs::read(&file.path).unwrap(), b"hello");
        assert_eq!(file.size, 5);
    }

    #[test]
    fn an_upload_held_on_disk_is_moved_in_with_the_digest_it_was_received_with() {
        let data = tempfile::tempdir().unwrap();
        let kept = KeptUploads::open(data.path()).unwrap();
        let held_file = data.path().join("received");
        std::fs::write(&held_file, b"hello").unwrap();
        let sha = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let held = kept.keep(&record(), Content::File { path: &held_file, sha256: sha }).unwrap();
        assert!(!held_file.exists(), "the received file is moved, not left behind");
        assert_eq!(kept.read_back(&held).unwrap().1.sha256, sha);
    }

    #[test]
    fn a_changed_or_missing_kept_file_is_refused() {
        let data = tempfile::tempdir().unwrap();
        let kept = KeptUploads::open(data.path()).unwrap();
        let held = kept.keep(&record(), Content::Bytes(b"hello")).unwrap();
        let path = data.path().join(KEPT_DIR).join(kept_name(&held).unwrap());
        std::fs::write(&path, b"hellO").unwrap();
        assert_eq!(kept.read_back(&held).unwrap_err(), GONE_OR_CHANGED);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(kept.read_back(&held).unwrap_err(), GONE_OR_CHANGED);
    }

    #[test]
    fn a_held_form_never_names_a_path() {
        let outside = json!({ "filename": "a", "content_type": "b", "size": 1, "sha256": "x", "kept": "../approvals.sqlite" });
        assert_eq!(kept_name(&outside), None);
        let data = tempfile::tempdir().unwrap();
        assert_eq!(KeptUploads::open(data.path()).unwrap().read_back(&outside).unwrap_err(), GONE_OR_CHANGED);
    }
}
