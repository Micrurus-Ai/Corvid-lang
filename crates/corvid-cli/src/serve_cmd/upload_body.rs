//! Reading a multipart upload into a route's input.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::response::Response;
use corvid_driver::Value;
use corvid_resolve::DefId;

use super::plain_answers::{bad_request, internal_error};
use super::route_table::RouteUploadPolicy;

pub(super) enum RouteRequestBody {
    Buffered(Bytes),
    StreamingUpload(Body),
}

/// Parse a multipart/form-data request into an `Upload<Format>` value
/// (slice 52c-2). Takes the FIRST file part, enforces the format's
/// accepted-MIME set and the max-size limit, and builds a struct value
/// carrying `filename` / `content_type` / `size` / `bytes` for the
/// `Upload` accessor methods. Returns a structured 400 on any
/// violation.
pub(super) async fn parse_multipart_upload(
    headers: &axum::http::HeaderMap,
    body: Body,
    format: Option<&str>,
    policy: &RouteUploadPolicy,
    held_uploads: Option<&corvid_runtime::held_upload::UploadDir>,
) -> Result<Value, Response> {
    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let boundary = match multer::parse_boundary(content_type) {
        Ok(b) => b,
        Err(_) => {
            return Err(bad_request(
                "invalid_upload",
                "expected a multipart/form-data request with a boundary",
            ))
        }
    };

    // Stream multipart data directly from the request body. This avoids
    // Axum's generic Bytes-extractor ceiling silently overriding the
    // source-declared upload policy, and lets Corvid stop reading as soon
    // as the declared file limit is crossed.
    let mut multipart = multer::Multipart::new(body.into_data_stream(), boundary);

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => {
                return Err(bad_request(
                    "invalid_upload",
                    "no file part found in the multipart request",
                ))
            }
            Err(e) => return Err(bad_request("invalid_upload", &e.to_string())),
        };
        // The upload is the first part that carries a file name; plain
        // form fields are skipped.
        let Some(filename) = field.file_name().map(|s| s.to_string()) else {
            continue;
        };
        let content_type = field
            .content_type()
            .map(|m| m.essence_str().to_string())
            .unwrap_or_default();

        // The accepted MIME set is the contract's single source of truth
        // (slice 52c-2) — every well-known format tag maps to its media
        // types, and an unknown/custom tag falls back to
        // `application/octet-stream`, so the runtime enforces exactly
        // what the contract advertised (never accepts a type the
        // frontend picker was told to reject).
        if !policy.accepted_mime.iter().any(|m| *m == content_type) {
            return Err(bad_request(
                "unsupported_media_type",
                &format!(
                    "`{content_type}` is not accepted for Upload<{}>; expected one of: {}",
                    format.unwrap_or("Format"),
                    policy.accepted_mime.join(", ")
                ),
            ));
        }

        // In memory up to `disk_over_mb`; past it, the file moves to a
        // private temporary file and the rest streams there, so memory per
        // request stays bounded by the threshold (U2). A writer dropped
        // before it finishes (a refusal, an error, a cancelled request)
        // deletes its file.
        let mut field = field;
        let mut data = Vec::new();
        let mut held: Option<corvid_runtime::held_upload::HeldUploadWriter> = None;
        let mut observed: u64 = 0;
        let disk_failure = |e: std::io::Error| {
            eprintln!("corvid serve: an upload could not be held on disk: {e}");
            internal_error("upload_storage_failed", "the upload could not be stored")
        };
        loop {
            let chunk = match field.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(e) => return Err(bad_request("invalid_upload", &e.to_string())),
            };
            observed = observed.saturating_add(chunk.len() as u64);
            if observed > policy.max_bytes {
                return Err(bad_request(
                    "upload_too_large",
                    &format!(
                        "upload exceeded the declared limit of {} bytes",
                        policy.max_bytes
                    ),
                ));
            }
            if held.is_none() && policy.disk_over_bytes.is_some_and(|over| observed > over) {
                // Checked at startup: a route declaring `disk_over_mb`
                // opens the directory or the server does not start.
                let Some(dir) = held_uploads else {
                    return Err(internal_error("upload_storage_missing", "the upload directory was not opened"));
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
                (file.size(), ("file".to_string(), Value::HeldUpload(Arc::new(file))))
            }
            // One shared buffer, not one value per byte: a 10 MB file is
            // 10 MB in memory, as the declared `max_bytes` assumes.
            None => (data.len() as u64, ("bytes".to_string(), Value::Bytes(corvid_crypto::Bytes::from(data)))),
        };
        let upload = corvid_driver::StructValue::new(
            DefId(0),
            "Upload",
            vec![
                ("filename".to_string(), Value::String(filename.into())),
                (
                    "content_type".to_string(),
                    Value::String(content_type.into()),
                ),
                ("size".to_string(), Value::Int(i64::try_from(size).unwrap_or(i64::MAX))),
                content,
            ],
        );
        return Ok(Value::Struct(upload));
    }
}

/// Append `chunk` to a held upload on the blocking pool, so a disk write
/// never stalls the threads serving other requests.
async fn write_held(
    mut writer: corvid_runtime::held_upload::HeldUploadWriter,
    chunk: Bytes,
) -> std::io::Result<corvid_runtime::held_upload::HeldUploadWriter> {
    tokio::task::spawn_blocking(move || writer.write(&chunk).map(|()| writer))
        .await
        .map_err(std::io::Error::other)?
}
