//! Reading a multipart upload into a route's input, through the one reader
//! both servers call (`corvid_runtime::upload_reading`).

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::response::{IntoResponse, Response};
use corvid_driver::Value;
use corvid_resolve::DefId;
use corvid_runtime::upload_reading::{UploadContent, UploadPolicy};

pub(super) enum RouteRequestBody {
    Buffered(Bytes),
    StreamingUpload(Body),
}

/// Parse a multipart/form-data request into an `Upload<Format>` value
/// carrying `filename` / `content_type` / `size` / `bytes` (or `file`, when
/// held on disk) for the `Upload` accessor methods. A refusal is answered
/// with the reader's status and body.
pub(super) async fn parse_multipart_upload(
    headers: &axum::http::HeaderMap,
    body: Body,
    format: Option<&str>,
    policy: &UploadPolicy,
    held_uploads: Option<&corvid_runtime::held_upload::UploadDir>,
) -> Result<Value, Response> {
    let content_type = headers.get(axum::http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let received = corvid_runtime::upload_reading::read_upload(content_type, body.into_data_stream(), format, policy, held_uploads)
        .await
        .map_err(|refusal| {
            if let Some(cause) = &refusal.cause {
                eprintln!("corvid serve: an upload could not be held on disk: {cause}");
            }
            let status = axum::http::StatusCode::from_u16(refusal.status).unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            (status, axum::Json(refusal.body())).into_response()
        })?;
    let [filename, content_type, size, bytes] = corvid_types::UPLOAD_FIELDS;
    let content = match received.content {
        // A held file stays on disk until the program asks for its content.
        UploadContent::Held(file) => ("file".to_string(), Value::HeldUpload(Arc::new(file))),
        UploadContent::Bytes(content) => (bytes.to_string(), Value::Bytes(content)),
    };
    let upload = corvid_driver::StructValue::new(
        DefId(0),
        "Upload",
        vec![
            (filename.to_string(), Value::String(received.filename.into())),
            (content_type.to_string(), Value::String(received.content_type.into())),
            (size.to_string(), Value::Int(i64::try_from(received.size).unwrap_or(i64::MAX))),
            content,
        ],
    );
    Ok(Value::Struct(upload))
}
