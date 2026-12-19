//! What a caller of `POST /actions/<name>` is told when the call is
//! refused before the action runs.
//!
//! `corvid serve` and a built server's route runner both answer from here,
//! so a refused call reads the same whichever server runs the program.

use serde_json::{json, Value};

use crate::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules};
use crate::JsonDecodeError;

/// The body that answers a request body not of its declared type, on every
/// server: the first refusal's `path`, `expected` and `found`, as before,
/// with `detail`, and every refused field in `refused`
/// (docs/proposals/one-answer-for-every-refused-value.md).
pub fn invalid_body(error: &JsonDecodeError) -> Value {
    body_refused(error).to_json()
}

/// [`invalid_body`] as the refused input it is.
pub fn body_refused(error: &JsonDecodeError) -> RefusedInput {
    RefusedInput::from_decoder(error_code(Sent::Body, WhichRules::BuiltIn), Sent::Body, error)
}

/// `error`'s refusals, each path put under `parameter`: where the value
/// sits in the input that was sent.
pub fn refused_under(parameter: &str, error: &JsonDecodeError) -> Vec<Value> {
    parameter_refusals(parameter, error).iter().map(Refused::entry).collect()
}

/// [`refused_under`] as refused values: every value the decoder refused
/// in `parameter`, one of an action's several.
pub fn parameter_refusals(parameter: &str, error: &JsonDecodeError) -> Vec<Refused> {
    Refused::every_from_decoder(Sent::ActionParameter, error).into_iter().map(|refused| refused.under(parameter)).collect()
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
    input_not_an_object().to_json()
}

/// [`not_an_object`] as the refused input it is.
pub fn input_not_an_object() -> RefusedInput {
    RefusedInput::whole(error_code(Sent::ActionParameter, WhichRules::BuiltIn), "the input is a JSON object with one field per parameter")
}

/// The input names a field that is no parameter of `action`.
pub fn unknown_parameter(action: &str, field: &str) -> Value {
    no_such_parameter(action, field).to_json()
}

/// [`unknown_parameter`] as the refused input it is.
pub fn no_such_parameter(action: &str, field: &str) -> RefusedInput {
    RefusedInput::whole(error_code(Sent::ActionParameter, WhichRules::BuiltIn), format!("`{field}` is not a parameter of `{action}`"))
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
    whole_input_refusal(error).to_json()
}

/// [`whole_input_refused_every`] as the refused input it is.
pub fn whole_input_refusal(error: &JsonDecodeError) -> RefusedInput {
    RefusedInput::from_decoder(error_code(Sent::ActionJson, WhichRules::BuiltIn), Sent::ActionJson, error)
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
