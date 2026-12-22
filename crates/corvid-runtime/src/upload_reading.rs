//! Reading a multipart upload into what a route receives: the one reader
//! `corvid serve` and a built server's route runner both call, so the two
//! accept the same files and refuse the rest with the same answers.

use futures::Stream;

use crate::held_upload::{HeldUpload, HeldUploadWriter, UploadDir};

/// A route's declared upload policy (`@upload(max_mb:, mime:, disk_over_mb:)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadPolicy {
    pub max_bytes: u64,
    /// The media types the contract advertises for the format.
    pub accepted_mime: Vec<String>,
    /// `disk_over_mb`: a file past this size is held on disk.
    pub disk_over_bytes: Option<u64>,
}

/// Where a received file's content is.
pub enum UploadContent {
    /// One shared buffer, not one value per byte: a 10 MB file is 10 MB in
    /// memory, as the declared `max_bytes` assumes.
    Bytes(corvid_crypto::Bytes),
    /// Past `disk_over_mb`, in a private temporary file.
    Held(HeldUpload),
}

/// The first file part of a multipart request, accepted by the policy.
pub struct ReceivedUpload {
    pub filename: String,
    pub content_type: String,
    pub size: u64,
    pub content: UploadContent,
}

/// Why an upload was refused: the answer's status, its `error` code and
/// its `detail` sentence, the same on both servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadRefusal {
    pub status: u16,
    pub error: &'static str,
    pub detail: String,
    /// What went wrong on the server's side, for its log only: never in
    /// the answer.
    pub cause: Option<String>,
}

impl UploadRefusal {
    fn bad_request(error: &'static str, detail: impl Into<String>) -> Self {
        Self { status: 400, error, detail: detail.into(), cause: None }
    }

    fn storage(error: &'static str, detail: &str, cause: Option<String>) -> Self {
        Self { status: 500, error, detail: detail.to_string(), cause }
    }

    /// The answer's JSON body.
    pub fn body(&self) -> serde_json::Value {
        serde_json::json!({ "error": self.error, "detail": self.detail })
    }
}

/// Read a multipart/form-data body into an `Upload<Format>`'s parts.
/// Takes the first part that carries a file name, enforces the format's
/// accepted media types and the size limit while reading, and holds a file
/// past `disk_over_bytes` on disk. Stops reading as soon as the declared
/// limit is crossed.
pub async fn read_upload<S, O, E>(
    request_content_type: &str,
    body: S,
    format: Option<&str>,
    policy: &UploadPolicy,
    held_uploads: Option<&UploadDir>,
) -> Result<ReceivedUpload, UploadRefusal>
where
    S: Stream<Item = Result<O, E>> + Send + 'static,
    O: Into<bytes::Bytes> + 'static,
    E: Into<Box<dyn std::error::Error + Send + Sync>> + 'static,
{
    let Ok(boundary) = multer::parse_boundary(request_content_type) else {
        return Err(UploadRefusal::bad_request("invalid_upload", "expected a multipart/form-data request with a boundary"));
    };
    let mut multipart = multer::Multipart::new(body, boundary);

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => return Err(UploadRefusal::bad_request("invalid_upload", "no file part found in the multipart request")),
            Err(e) => return Err(UploadRefusal::bad_request("invalid_upload", e.to_string())),
        };
        // The upload is the first part that carries a file name; plain
        // form fields are skipped.
        let Some(filename) = field.file_name().map(|s| s.to_string()) else {
            continue;
        };
        let content_type = field.content_type().map(|m| m.essence_str().to_string()).unwrap_or_default();

        // The accepted set is the contract's: every well-known format tag
        // maps to its media types, and an unknown tag to
        // `application/octet-stream`, so a server enforces exactly what the
        // contract told the interface's file picker.
        if !policy.accepted_mime.iter().any(|m| *m == content_type) {
            return Err(UploadRefusal::bad_request(
                "unsupported_media_type",
                format!(
                    "`{content_type}` is not accepted for Upload<{}>; expected one of: {}",
                    format.unwrap_or("Format"),
                    policy.accepted_mime.join(", ")
                ),
            ));
        }

        // In memory up to `disk_over_bytes`; past it, the file moves to a
        // private temporary file and the rest streams there, so memory per
        // request stays bounded by the threshold. A writer dropped before
        // it finishes (a refusal, an error, a cancelled request) deletes
        // its file.
        let mut field = field;
        let mut data = Vec::new();
        let mut held: Option<HeldUploadWriter> = None;
        let mut observed: u64 = 0;
        let disk_failure = |e: std::io::Error| UploadRefusal::storage("upload_storage_failed", "the upload could not be stored", Some(e.to_string()));
        loop {
            let chunk = match field.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(e) => return Err(UploadRefusal::bad_request("invalid_upload", e.to_string())),
            };
            observed = observed.saturating_add(chunk.len() as u64);
            if observed > policy.max_bytes {
                return Err(UploadRefusal::bad_request(
                    "upload_too_large",
                    format!("upload exceeded the declared limit of {} bytes", policy.max_bytes),
                ));
            }
            if held.is_none() && policy.disk_over_bytes.is_some_and(|over| observed > over) {
                // Checked at start: a route declaring `disk_over_mb` opens
                // the directory or the server does not start.
                let Some(dir) = held_uploads else {
                    return Err(UploadRefusal::storage("upload_storage_missing", "the upload directory was not opened", None));
                };
                let writer = dir.writer().map_err(disk_failure)?;
                held = Some(write_held(writer, std::mem::take(&mut data).into()).await.map_err(disk_failure)?);
            }
            match held.take() {
                Some(writer) => held = Some(write_held(writer, chunk).await.map_err(disk_failure)?),
                None => data.extend_from_slice(&chunk),
            }
        }

        let (size, content) = match held {
            Some(writer) => {
                let file = tokio::task::spawn_blocking(move || writer.finish())
                    .await
                    .map_err(|e| disk_failure(std::io::Error::other(e)))?
                    .map_err(disk_failure)?;
                (file.size(), UploadContent::Held(file))
            }
            None => (data.len() as u64, UploadContent::Bytes(corvid_crypto::Bytes::from(data))),
        };
        return Ok(ReceivedUpload { filename, content_type, size, content });
    }
}

/// Append `chunk` to a held upload on the blocking pool, so a disk write
/// never stalls the threads serving other requests.
async fn write_held(mut writer: HeldUploadWriter, chunk: bytes::Bytes) -> std::io::Result<HeldUploadWriter> {
    tokio::task::spawn_blocking(move || writer.write(&chunk).map(|()| writer)).await.map_err(std::io::Error::other)?
}

/// `upload.text()`: the file's content as text, each byte sequence that is
/// not UTF-8 read as U+FFFD, as both servers read it.
pub fn upload_text(content: &[u8]) -> String {
    String::from_utf8_lossy(content).into_owned()
}

/// The SHA-256 a trace records for an upload instead of its content, in
/// lowercase hex: the one digest both tiers write.
pub fn upload_sha256_hex(content: &corvid_crypto::Bytes) -> String {
    corvid_crypto::sha256(content).to_hex()
}
