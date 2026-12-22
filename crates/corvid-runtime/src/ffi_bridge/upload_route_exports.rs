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

use serde_json::{json, Value};

use crate::upload_reading::{read_upload, UploadContent, UploadPolicy};

/// What a route's table says of its upload.
#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct UploadEntry {
    /// The format tag, named in a refusal.
    format: Option<String>,
    max_bytes: u64,
    accepted_mime: Vec<String>,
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
    // In memory only: a route that holds a file on disk is refused at build.
    let policy = UploadPolicy { max_bytes: entry.max_bytes, accepted_mime: entry.accepted_mime.clone(), disk_over_bytes: None };
    let read = read_upload(media_type.trim_end(), futures::stream::iter(chunks), entry.format.as_deref(), &policy, None);
    let received = match super::wait(&super::tokio_handle::tokio_handle(), read) {
        Ok(received) => received,
        Err(refusal) if refusal.status == 400 => super::route_runner_exports::answer_refused(&refusal.body()),
        Err(refusal) => super::route_runner_exports::stop(format!("the upload could not be read: {}", refusal.detail)),
    };
    let UploadContent::Bytes(content) = received.content else {
        super::route_runner_exports::stop("internal error: an upload was held on disk with no directory to hold it".into())
    };
    let [filename, content_type, size, bytes] = corvid_types::UPLOAD_FIELDS;
    json!({
        filename: received.filename,
        content_type: received.content_type,
        size: received.size,
        bytes: content.to_base64_url(),
    })
}
