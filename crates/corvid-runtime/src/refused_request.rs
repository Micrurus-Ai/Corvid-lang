//! The record of a refused request: the last event of its run, on both
//! servers, saying that the request was refused and how, and nothing it
//! sent. `corvid serve` and a built server's route runner each call
//! [`record_refused_request`] with the answer they send, so the two record
//! a refusal alike from one definition.

use crate::Runtime;

/// The host event a refused request's run ends with: the answer's status
/// and the public error code its body carries (`invalid_body`,
/// `invalid_query`, ...). It holds no detail text, field name or value the
/// request sent, so a refused secret or a person's data never reaches a
/// trace.
pub const REQUEST_REFUSED_EVENT: &str = "request.refused";

/// What a refusal answered with `status` and `body` records: its status and
/// the error code `body` carries, or `None` when the body carries none.
pub fn refused_request_payload(status: u16, body: &[u8]) -> Option<serde_json::Value> {
    let body: serde_json::Value = serde_json::from_slice(body).ok()?;
    let error = body.get("error")?.as_str()?;
    Some(serde_json::json!({ "status": status, "error": error }))
}

/// Record, in `runtime`'s run, that its request was refused with `status`
/// and `body`, the answer sent: see [`REQUEST_REFUSED_EVENT`]. Nothing is
/// recorded when the run records no trace, or the body carries no error
/// code.
pub fn record_refused_request(runtime: &Runtime, status: u16, body: &[u8]) {
    if !runtime.tracer().is_enabled() {
        return;
    }
    if let Some(payload) = refused_request_payload(status, body) {
        runtime.emit_host_event(REQUEST_REFUSED_EVENT, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_records_its_status_and_code_and_nothing_it_was_sent() {
        let body = br#"{"error":"invalid_body","detail":"field `password` is not a valid Int: hunter2","refused":[{"path":"password","sent":"hunter2"}]}"#;
        let payload = refused_request_payload(400, body).unwrap();
        assert_eq!(payload, serde_json::json!({ "status": 400, "error": "invalid_body" }));
        assert!(!payload.to_string().contains("hunter2") && !payload.to_string().contains("password"));
    }

    #[test]
    fn an_answer_with_no_error_code_records_nothing() {
        assert_eq!(refused_request_payload(400, b"not json"), None);
        assert_eq!(refused_request_payload(400, br#"{"detail":"x"}"#), None);
    }
}
