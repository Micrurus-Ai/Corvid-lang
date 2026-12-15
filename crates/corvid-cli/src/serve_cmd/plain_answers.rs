//! The JSON answers every part of the server gives for a refused or failed
//! request.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_driver::Value;
use corvid_vm::JsonDecodeError;

use super::ServeState;

/// The answer to a request no route takes: `{"error", "detail"}`.
pub(super) fn no_route(status: StatusCode, error: &str, detail: &str) -> Response {
    (status, Json(serde_json::json!({ "error": error, "detail": detail }))).into_response()
}

/// A JSON error `Response` with the given status (slice 52f). The body is
/// deliberately generic — the specific reason is in the audit log, not
/// leaked to the caller.
pub(super) fn auth_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        format!("{{\"error\":\"{message}\"}}"),
    )
        .into_response()
}

pub(super) fn bad_request(error: &str, detail: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": error, "detail": detail })),
    )
        .into_response()
}

/// 400 for a JSON body that does not match the route's declared type.
/// `path`, `expected` and `found` locate the problem for the client.
/// Decode part of a request and hold it to the calc rules of its type
/// (calc refinements): the one step, so no request value is decoded with
/// its rules left unchecked. A decode error is `decode`'s own. A value a
/// rule refuses is `400` under `error`, naming the field, with the
/// rule's message for people.
pub(super) fn holding_rules<E>(
    state: &ServeState,
    error: &str,
    decode: impl FnOnce() -> Result<Value, E>,
) -> Result<Result<Value, E>, Response> {
    corvid_vm::decode_holding_rules(&state.ir, &state.runtime, decode).map_err(|refused| {
        // What was refused, without the error's place in the source: a
        // value from a request has none, and "[0..0]" in front of the
        // author's message means nothing to the person who sent it.
        let said = refused.kind.to_string();
        let mut body = serde_json::json!({ "error": error, "detail": said });
        if let corvid_vm::InterpErrorKind::RuleRefused { slot, rule, message, .. } = &refused.kind {
            body["field"] = serde_json::json!(slot);
            body["rule"] = serde_json::json!(rule);
            if let Some(message) = message {
                body["message"] = serde_json::json!(message);
            }
            return (StatusCode::BAD_REQUEST, Json(body)).into_response();
        }
        // A rule that could not be run is the server's failure, not the caller's.
        (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": "rule_not_checked", "detail": said }))).into_response()
    })
}

pub(super) fn invalid_body(error: &JsonDecodeError) -> Response {
    let mut body = error.to_json();
    body["error"] = serde_json::json!("invalid_body");
    body["detail"] = serde_json::json!(error.message());
    (StatusCode::BAD_REQUEST, Json(body)).into_response()
}

pub(super) fn internal_error(error: &str, detail: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": error, "detail": detail })),
    )
        .into_response()
}
