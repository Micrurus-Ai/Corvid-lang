//! What a Corvid server answers an assistant in the Model Context Protocol:
//! the protocol version it speaks, the `initialize` reply, the JSON-RPC
//! result and error shapes, an action's answer as a tool result, and the
//! answer to a call held for the person's confirmation.
//!
//! `corvid serve`'s assistant endpoint and a built server's runner both
//! answer from here, so an assistant is told the same by either
//! (`docs/proposals/built-servers-serve-assistants.md`).

use serde_json::{json, Value};

/// The protocol version Corvid's servers speak when a client names none.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// Where the assistant endpoint is served.
pub const MCP_PATH: &str = "/mcp";

/// How long a call held for the person's confirmation waits for them.
/// Fixed: a short window only removes risk, and a longer one is a decision
/// for the grant's own lifetime.
pub const CONFIRMATION_WINDOW_MS: u64 = 15 * 60 * 1000;

/// A request that is not JSON.
pub const PARSE_ERROR: i64 = -32700;
/// A method the endpoint does not answer.
pub const METHOD_NOT_FOUND: i64 = -32601;
/// A tool the caller may not call, or that does not exist; the answer
/// never says which.
pub const INVALID_PARAMS: i64 = -32602;

/// The `initialize` reply: the client's protocol version when it names
/// one, tools as the one capability, and Corvid as the server.
pub fn initialize_result(request: &Value) -> Value {
    json!({
        "protocolVersion": request["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION),
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "corvid", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// A JSON-RPC success reply.
pub fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// A JSON-RPC error reply.
pub fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The error for a tool the caller may not call: the same as for one that
/// does not exist.
pub fn unknown_tool(id: Value, name: &str) -> Value {
    error(id, INVALID_PARAMS, &format!("Unknown tool: {name}"))
}

/// An action's answer as a tool result: its value on success, the approval
/// it waits for when an `approve` inside it queued one (`202`), and a tool
/// error naming the refusal otherwise.
pub fn tool_result(action: &str, status: u16, body: &[u8]) -> Value {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if status == 202 {
        return json!({
            "content": [{ "type": "text", "text": format!("`{action}` is waiting for an approval before it runs.") }],
            "structuredContent": { "status": "approval_required", "approval": value },
        });
    }
    if (200..300).contains(&status) {
        return json!({
            "content": [{ "type": "text", "text": value.to_string() }],
            "structuredContent": { "status": "done", "result": value },
        });
    }
    refused_tool(&value, "the action did not run")
}

/// A tool error from a refusal's body: its `detail`, else its `error`.
pub fn refused_tool(refusal: &Value, otherwise: &str) -> Value {
    let detail = refusal["detail"].as_str().or_else(|| refusal["error"].as_str()).unwrap_or(otherwise).to_string();
    json!({ "isError": true, "content": [{ "type": "text", "text": detail }], "structuredContent": refusal })
}

/// The answer to a call held for the person's confirmation: what happens
/// next, and the two paths the person decides it at.
pub fn held_for_confirmation(action: &str, confirmation: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": format!(
            "`{action}` waits for the person you act for to confirm it in the page; it expires in 15 minutes."
        ) }],
        "structuredContent": {
            "status": "confirmation_required",
            "confirmation_id": confirmation,
            "confirm": format!("/__confirmations/{confirmation}/confirm"),
            "decline": format!("/__confirmations/{confirmation}/decline"),
        },
    })
}

/// The refusal of a call to `POST /actions/<name>` under a grant that names
/// the action at `confirm`: the person confirms it, through `/mcp`.
pub fn confirmation_required(action: &str) -> Value {
    json!({
        "error": "confirmation_required",
        "detail": format!("`{action}` needs the person's confirmation for this grant; call it through {MCP_PATH}"),
    })
}

/// The answer when a held call could not be kept.
pub fn not_held() -> Value {
    json!({ "isError": true, "content": [{ "type": "text", "text": "the request could not be kept for confirmation" }] })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers an assistant reads are held word for word: both servers
    /// give them, and an assistant may already depend on them.
    #[test]
    fn an_assistant_is_answered_in_these_words() {
        assert_eq!(initialize_result(&json!({}))["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(initialize_result(&json!({ "params": { "protocolVersion": "2024-11-05" } }))["protocolVersion"], "2024-11-05");
        assert_eq!(unknown_tool(json!(3), "hide_card"), json!({ "jsonrpc": "2.0", "id": 3, "error": { "code": -32602, "message": "Unknown tool: hide_card" } }));
        assert_eq!(tool_result("pin_card", 200, br#""ana pinned it""#)["structuredContent"], json!({ "status": "done", "result": "ana pinned it" }));
        assert_eq!(tool_result("refund", 202, br#"{"approval":"a1"}"#)["structuredContent"]["status"], "approval_required");
        let refused = tool_result("pin_card", 403, br#"{"error":"insufficient authority"}"#);
        assert_eq!((refused["isError"].clone(), refused["content"][0]["text"].clone()), (json!(true), json!("insufficient authority")));
        let held = held_for_confirmation("tag_card", "c1");
        assert_eq!(held["structuredContent"]["confirm"], "/__confirmations/c1/confirm");
        assert_eq!(held["content"][0]["text"], "`tag_card` waits for the person you act for to confirm it in the page; it expires in 15 minutes.");
    }
}
