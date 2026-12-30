//! What a caller of `POST /actions/<name>` is told when the call is
//! refused before the action runs.
//!
//! `corvid serve` and a built server's route runner both answer from here,
//! so a refused call reads the same whichever server runs the program.

use serde_json::{json, Value};

use crate::refused_input::{error_code, one_line_because, Kind, Refused, RefusedInput, Sent, WhichRules, Why};
use crate::repeated_keys::RepeatedKey;
use crate::JsonDecodeError;

/// The refusal of a request body not of its declared type, on every
/// server: the first refusal's `path`, `expected` and `found` with
/// `detail`, and every refused field in `refused`
/// (docs/proposals/one-answer-for-every-refused-value.md).
pub fn body_refused(error: &JsonDecodeError) -> RefusedInput {
    RefusedInput::from_decoder(error_code(Sent::Body, WhichRules::BuiltIn), Sent::Body, error)
}

/// Every value the decoder refused in `parameter`, one of an action's
/// several: each path is put under the parameter, where the value sits
/// in the input that was sent.
pub fn parameter_refusals(parameter: &str, error: &JsonDecodeError) -> Vec<Refused> {
    Refused::every_from_decoder(Sent::ActionParameter, error).into_iter().map(|refused| refused.under(parameter)).collect()
}

/// The refusal of JSON that was `sent` and gives a key more than one
/// value, naming each key it repeats; `None` when it repeats none. A body
/// that says two things is not read any further, so nothing else in it is
/// refused beside them. Each is told what a form's field given twice is
/// told ([`Why::GivenMoreThanOnce`]), and the values it was given are not
/// repeated: no type has read them, so one may be a secret.
///
/// Both servers answer a route's and an action's JSON from here, as do an
/// assistant's call and `corvid act --json`.
pub fn keys_given_twice(repeated: &[RepeatedKey], sent: Sent) -> Option<RefusedInput> {
    let refused = |path: String, key: &RepeatedKey| {
        Refused::by_decoder(sent, path, "one value", format!("{} values", key.times()), None).because(Why::GivenMoreThanOnce)
    };
    let refused = repeated
        .iter()
        .map(|key| match key.under_the_top() {
            // One of an action's several parameters, as a value refused in
            // one is named.
            Some((parameter, inside)) if sent == Sent::ActionParameter => refused(inside, key).under(parameter),
            _ => refused(key.path(), key),
        })
        .collect();
    RefusedInput::new(error_code(sent, WhichRules::BuiltIn), refused)
}

/// The media types an action's input arrives in, for the `415` that
/// answers any other.
pub const EXPECTED_MEDIA_TYPES: &str = "expected application/json or application/x-www-form-urlencoded";

/// The media type a route's form arrives in, for the `415` that answers
/// any other, on both servers.
pub const EXPECTED_FORM_MEDIA_TYPE: &str = "expected application/x-www-form-urlencoded";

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
/// parameter. It is told what a record sent as something else is told.
pub fn input_not_an_object() -> RefusedInput {
    RefusedInput::whole(error_code(Sent::ActionParameter, WhichRules::BuiltIn), one_line_because("", &Why::NotA(Kind::Object)))
}

/// The input names a field that is no parameter of the action. It is
/// told what a record's key that is no field is told, naming the key.
pub fn no_such_parameter(_action: &str, field: &str) -> RefusedInput {
    RefusedInput::whole(error_code(Sent::ActionParameter, WhichRules::BuiltIn), one_line_because(field, &Why::NotAField))
}

/// The decoder's refusal of the one declared type that is an action's
/// whole input, with every refused field in `refused`.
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
