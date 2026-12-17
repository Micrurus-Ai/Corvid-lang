//! What a caller of `POST /actions/<name>` is told when the call is
//! refused before the action runs.
//!
//! `corvid serve` and a built server's route runner both answer from here,
//! so a refused call reads the same whichever server runs the program.

use serde_json::{json, Value};

use crate::JsonDecodeError;

/// The body that answers a request body not of its declared type, on every
/// server: the first refusal's `path`, `expected` and `found`, as before,
/// with `detail`, and every refused field in `refused`
/// (docs/proposals/one-answer-for-every-refused-value.md).
pub fn invalid_body(error: &JsonDecodeError) -> Value {
    let mut body = error.to_json();
    body["error"] = json!("invalid_body");
    body["detail"] = json!(error.message());
    body["refused"] = error.refused_json();
    body
}

/// `error`'s refusals, each path put under `parameter`: where the value
/// sits in the input that was sent.
pub fn refused_under(parameter: &str, error: &JsonDecodeError) -> Vec<Value> {
    let Value::Array(entries) = error.refused_json() else { return Vec::new() };
    entries
        .into_iter()
        .map(|mut entry| {
            let inner = entry["path"].as_str().unwrap_or("").to_string();
            let joined = if inner.is_empty() {
                parameter.to_string()
            } else if inner.starts_with('[') {
                format!("{parameter}{inner}")
            } else {
                format!("{parameter}.{inner}")
            };
            entry["path"] = json!(joined);
            entry
        })
        .collect()
}

/// The media types an action's input arrives in, for the `415` that
/// answers any other.
pub const EXPECTED_MEDIA_TYPES: &str = "expected application/json or application/x-www-form-urlencoded";

/// The header a caller names an attempt with, so its retries answer once.
pub const IDEMPOTENCY_KEY: &str = "idempotency-key";

/// The `error` and `detail` that answer an `Idempotency-Key` sent to a
/// program that declares no `retries answered for:`.
pub const RETRIES_NOT_DECLARED: (&str, &str) =
    ("retries_not_declared", "this server keeps no answers for retried calls; it declares no `retries answered for:`");

/// The body of a `415`.
pub fn unsupported_media_type(detail: &str) -> Value {
    json!({ "error": "unsupported_media_type", "detail": detail })
}

/// The input is not an object, where the action reads one field per
/// parameter.
pub fn not_an_object() -> Value {
    json!({ "error": "invalid_input", "detail": "the input is a JSON object with one field per parameter" })
}

/// The input names a field that is no parameter of `action`.
pub fn unknown_parameter(action: &str, field: &str) -> Value {
    json!({ "error": "invalid_input", "detail": format!("`{field}` is not a parameter of `{action}`") })
}

/// `refused`, the decoder's located refusal of parameter `name`, as the
/// call's refusal.
pub fn parameter_refused(name: &str, mut refused: Value, message: &str) -> Value {
    refused["error"] = json!("invalid_input");
    refused["parameter"] = json!(name);
    refused["detail"] = json!(format!("parameter `{name}`: {message}"));
    refused
}

/// `refused`, the decoder's located refusal of the one declared type that
/// is the whole input, as the call's refusal.
pub fn whole_input_refused(mut refused: Value, message: &str) -> Value {
    refused["error"] = json!("invalid_body");
    refused["detail"] = json!(message);
    refused
}

/// [`whole_input_refused`] with every refused field in `refused`.
pub fn whole_input_refused_every(error: &JsonDecodeError) -> Value {
    let mut body = whole_input_refused(error.to_json(), &error.message());
    body["refused"] = error.refused_json();
    body
}

/// The body of the `403` that answers a grant which does not cover
/// `action`, or an action its source does not offer to assistants.
pub fn not_granted(action: &str) -> Value {
    json!({ "error": "not_granted", "detail": format!("the grant does not cover `{action}`") })
}

/// Why `action`'s parameter `name` cannot come from `source` text (a form
/// field, a flag): no single text value can carry its type.
pub fn parameter_needs_json(action: &str, name: &str, source: &str) -> String {
    format!("parameter `{name}` of `{action}` cannot come from a {source} value; send this action JSON")
}
