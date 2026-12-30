//! What a Corvid server answers an assistant in the Model Context Protocol:
//! the protocol version it speaks, the `initialize` reply, the JSON-RPC
//! result and error shapes, an action's answer as a tool result, and the
//! answer to a call held for the person's confirmation.
//!
//! `corvid serve`'s assistant endpoint and a built server's runner both
//! answer from here, so an assistant is told the same by either
//! (`docs/proposals/built-servers-serve-assistants.md`).

use corvid_public_json::action_input_refusals::keys_given_twice;
use corvid_public_json::refused_input::{one_line_because, Sent, Why};
use corvid_public_json::repeated_keys::{read_noting_repeats, RepeatedKey};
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
/// A request that is JSON and not one call: it gives a key two values.
pub const INVALID_REQUEST: i64 = -32600;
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

/// What an assistant asked, read from its request's body.
#[derive(Debug)]
pub struct Asked {
    pub request: Value,
    /// Each key a call's `params.arguments` holds more than once, placed
    /// within the arguments. They are the action's input, so they are
    /// refused as one ([`arguments_given_twice`]), once the caller is known
    /// to be offered the action.
    pub repeated_arguments: Vec<RepeatedKey>,
}

/// Read an assistant's request, or the JSON-RPC error that answers one
/// that is not JSON, or that gives a key of the call itself two values:
/// which action it calls must not depend on which of two names is read.
pub fn read_request(body: &[u8]) -> Result<Asked, Value> {
    let Ok((request, repeated)) = read_noting_repeats(body) else {
        return Err(error(Value::Null, PARSE_ERROR, "the request is not JSON"));
    };
    let mut repeated_arguments = Vec::new();
    for key in &repeated {
        match key.inside(&["params", "arguments"]) {
            Some(argument) => repeated_arguments.push(argument),
            None => {
                // Which of two ids it is a reply to is not known either.
                let id = if repeated.iter().any(|key| key.path() == "id") { Value::Null } else { request["id"].clone() };
                return Err(error(id, INVALID_REQUEST, &one_line_because(&key.path(), &Why::GivenMoreThanOnce)));
            }
        }
    }
    Ok(Asked { request, repeated_arguments })
}

/// The tool error for a call whose arguments give a key two values, as
/// `POST /actions/<name>` refuses the same input; `None` when they give
/// none. `whole` is whether one record is the action's whole input.
pub fn arguments_given_twice(repeated: &[RepeatedKey], whole: bool) -> Option<Value> {
    let sent = if whole { Sent::ActionJson } else { Sent::ActionParameter };
    keys_given_twice(repeated, sent).map(|refused| refused_tool(&refused.to_json(), "the input was refused"))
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

/// The most characters of an assistant's own words a call's record keeps
/// ([`assistant_said`]). Long enough for a few sentences of why; short
/// enough that the words cannot crowd out what was done on the person's
/// page, or fill their history.
pub const MOST_SAID: usize = 500;

/// What an assistant said about its call, as the person's history keeps
/// it. MCP's `tools/call` has no field for a reason, so it travels in the
/// call's `params._meta.reason`, the protocol's own place for what is not
/// the tool's input: never in `arguments`, where an action's own input
/// named `reason` lives. At most [`MOST_SAID`] characters, ending in `…`
/// when cut; every control or direction-changing character a space, so
/// the words cannot reorder or hide what is shown around them; nothing
/// when absent, blank or not text. These are the assistant's words, kept
/// as data: nothing decides by them, and no server reports them as fact.
pub fn assistant_said(params: &Value) -> Option<String> {
    let said = params.get("_meta")?.get("reason")?.as_str()?;
    let cleaned: String = said
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') { ' ' } else { c })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.chars().count() <= MOST_SAID {
        return Some(cleaned.to_string());
    }
    let mut cut: String = cleaned.chars().take(MOST_SAID - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    Some(cut)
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

    /// A refusal an action returned (`Type.field.check(value)`) reaches an
    /// assistant as a refused input does: a tool error whose text names
    /// the field and says the sentence, with every entry beside it.
    #[test]
    fn a_returned_refusal_is_a_tool_error_the_assistant_can_correct() {
        use corvid_public_json::refused_input::Sent;
        let returned = json!({ "tag": "err", "err": { "field": "name", "rule": "len_between(2, 60)", "message": "Write text of 2 to 60 characters.", "found": "\"A\"" } });
        let body = corvid_public_json::returned_refusal::of_answer(&returned, Sent::ActionParameter, &[]).unwrap().to_json_text();
        let told = tool_result("add_person", 400, body.as_bytes());
        assert_eq!(told["isError"], json!(true));
        assert_eq!(told["content"][0]["text"], "`name`: Write text of 2 to 60 characters.");
        let entry = &told["structuredContent"]["refused"][0];
        assert_eq!((&entry["path"], &entry["rule"], &entry["value"]), (&json!("name"), &json!("len_between(2, 60)"), &json!("A")));
    }

    /// An assistant's reason is kept as its words, cleaned and capped, and
    /// is never read from the action's own inputs.
    #[test]
    fn an_assistants_reason_is_kept_as_its_own_words_and_capped() {
        let said = |params: Value| assistant_said(&params);
        assert_eq!(said(json!({ "_meta": { "reason": "  The card is finished.  " } })).as_deref(), Some("The card is finished."));
        assert_eq!(said(json!({ "arguments": { "reason": "an input of the action" } })), None, "an input named reason is the action's");
        assert_eq!(said(json!({ "_meta": { "reason": 7 } })), None);
        assert_eq!(said(json!({ "_meta": { "reason": " \n " } })), None);
        assert_eq!(said(json!({})), None);
        assert_eq!(said(json!({ "_meta": { "reason": "line\none\u{202E}gnp.exe" } })).as_deref(), Some("line one gnp.exe"));
        let long = said(json!({ "_meta": { "reason": "é".repeat(MOST_SAID + 40) } })).unwrap();
        assert_eq!(long.chars().count(), MOST_SAID);
        assert!(long.ends_with('…'), "a cut reason says it was cut");
        let exact = "a".repeat(MOST_SAID);
        assert_eq!(said(json!({ "_meta": { "reason": exact.clone() } })), Some(exact), "a reason at the cap is kept whole");
    }
}
