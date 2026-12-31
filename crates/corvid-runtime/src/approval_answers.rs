//! What a caller is told when their request reaches an `approve`: that it
//! waits for a reviewer, or that it was refused.
//!
//! Every Corvid server answers from here, so a person, a program and an
//! assistant read the same words whichever server queued the approval.

/// Where the state of approval `id` is read: by a reviewer, and by the
/// person who made the request. A queued answer's `Location` and `poll`.
pub fn poll_address(approval_id: &str) -> String {
    format!("/__approvals/{approval_id}")
}

/// The body of the `202` a request is answered with when its approval was
/// queued.
pub fn queued(approval_id: &str) -> serde_json::Value {
    serde_json::json!({
        "approval_id": approval_id,
        "status": "pending",
        "poll": poll_address(approval_id),
        "detail": "this write is approval-gated; a pending approval has been queued. Poll the `poll` URL for the decision.",
    })
}

/// The body of the `403` a request is answered with when its approver
/// said no: there was nobody to queue the approval for.
pub fn required() -> serde_json::Value {
    serde_json::json!({
        "error": "approval_required",
        "detail": "this write is approval-gated and the approver denied it.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_answer_names_the_address_to_poll() {
        let body = queued("serve-1-0");
        assert_eq!(body["approval_id"], "serve-1-0");
        assert_eq!(body["status"], "pending");
        assert_eq!(body["poll"], "/__approvals/serve-1-0");
        assert_eq!(required()["error"], "approval_required");
    }

    /// The application's OpenAPI document describes this body, key by key.
    #[test]
    fn a_queued_answer_is_the_one_the_openapi_document_describes() {
        let described = corvid_abi::openapi::approval_queued_schema();
        let body = queued("serve-1-0");
        let written: Vec<&String> = body.as_object().unwrap().keys().collect();
        assert_eq!(described["properties"].as_object().unwrap().keys().collect::<Vec<_>>(), written);
        assert_eq!(described["required"].as_array().unwrap().len(), written.len());
        assert_eq!(described["properties"]["status"]["enum"][0], body["status"]);
    }
}
