//! The JSON answers every part of the server gives for a refused or failed
//! request.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_driver::Value;
use corvid_public_json::refused_input::{RefusedInput, Sent};
use corvid_vm::JsonDecodeError;

use super::ServeState;

/// The answer to a request no route takes: `{"error", "detail"}`.
pub(super) fn no_route(status: StatusCode, error: &str, detail: &str) -> Response {
    (status, Json(serde_json::json!({ "error": error, "detail": detail }))).into_response()
}

/// The answer to a path that reaches no route (`corvid_runtime::route_path`).
pub(super) fn no_route_answers() -> Response {
    no_route(StatusCode::NOT_FOUND, "not_found", "no route answers this path")
}

/// A JSON error `Response` with the given status (slice 52f). The body is
/// deliberately generic — the specific reason is in the audit log, not
/// leaked to the caller.
pub(super) fn auth_error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}

pub(super) fn bad_request(error: &str, detail: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": error, "detail": detail })),
    )
        .into_response()
}

/// Decode part of a request and hold it to the calc rules of its type
/// (calc refinements): the one step, so no request value is decoded with
/// its rules left unchecked. A decode error is `decode`'s own. A value a
/// rule refuses in what was `sent` is `400` under that part's code,
/// naming the field, with the rule's message for people. When the decode
/// fails, its error comes with the values the rules refuse beside it, for
/// [`refused_values`].
pub(super) fn holding_rules<E>(
    state: &ServeState,
    sent: Sent,
    decode: impl FnOnce() -> Result<Value, E>,
) -> Result<Result<Value, corvid_vm::Undecoded<E>>, Response> {
    corvid_vm::decode_holding_rules(&state.ir, &state.runtime, decode).map_err(|refused| {
        if matches!(refused.first.kind, corvid_vm::InterpErrorKind::RuleRefused { .. }) {
            return (StatusCode::BAD_REQUEST, Json(crate::action_calls::rule_refusal(sent, &refused))).into_response();
        }
        // A rule that could not be run is the server's failure, not the caller's.
        let not_checked = crate::action_calls::rule_refusal_under(corvid_public_json::calc_rule_answers::RULE_NOT_CHECKED, sent, &refused);
        (StatusCode::INTERNAL_SERVER_ERROR, Json(not_checked)).into_response()
    })
}

/// 400 with `refused`, the values of what was `sent` that did not decode,
/// also naming each value a calc rule refuses: every refused value in one
/// answer.
pub(super) fn refused_values(mut refused: RefusedInput, sent: Sent, by_rules: &corvid_vm::AlsoRefused) -> Response {
    by_rules.add_to_input(sent, &mut refused);
    json_text_answer(StatusCode::BAD_REQUEST, refused.to_json_text())
}

/// `text`, JSON already written, as the answer with `status`: what
/// [`Json`] would answer for it, with each refused value as it was sent
/// ([`RefusedInput::to_json_text`]).
pub(super) fn json_text_answer(status: StatusCode, text: String) -> Response {
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], text).into_response()
}

/// 400 for a JSON body that does not match the route's declared type.
/// `path`, `expected` and `found` locate the problem for the client.
pub(super) fn invalid_body(undecoded: &corvid_vm::Undecoded<JsonDecodeError>) -> Response {
    refused_values(corvid_public_json::action_input_refusals::body_refused(&undecoded.error), Sent::Body, &undecoded.by_rules)
}

pub(super) fn internal_error(error: &str, detail: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": error, "detail": detail })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn auth_error_escapes_message_json() {
        let message = "say \"hello\" \\ bye";
        let resp = auth_error(StatusCode::UNAUTHORIZED, message);
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            resp.headers().get(axum::http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("application/json")
        );
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&body).expect("valid JSON");
        assert_eq!(parsed, serde_json::json!({ "error": message }));
    }
}
