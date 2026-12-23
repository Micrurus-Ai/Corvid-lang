//! A built server's assistant endpoint: `POST /mcp`, the Model Context
//! Protocol over HTTP, for the actions the source offers with an
//! `assistants:` line.
//!
//! The server hands the request to its runner, with [`ASSISTANT_ENV`] set,
//! the caller's credentials on one line of standard input and the body
//! after it. The runner checks the caller as `corvid serve` does (a
//! person's session, or a grant they made), then answers from
//! `crate::assistant_answers`, the replies `corvid serve` gives.
//!
//! `tools/list` shows the offered actions the person may call now, and
//! through a grant only those the grant names. A call to one of them is
//! refused by name for now: a built server lists an assistant's tools but
//! runs them under `corvid serve` only (`docs/proposals/built-servers-serve-assistants.md`).

use serde::Deserialize;
use serde_json::{json, Value};

use super::route_runner_exports::{answer_envelope, answer_policy_refusal, authorization_trace, authorize, now_ms, send_answer, session_store, Credentials, PolicyEntry, RouteTable};
use crate::assistant_answers::{self as answers, MCP_PATH};

/// Set, to `1`, on a runner started to answer `POST /mcp`.
pub const ASSISTANT_ENV: &str = "CORVID_ASSISTANT";

/// The caller's credentials, as the server hands them over.
#[derive(Deserialize)]
struct AssistantRequest {
    #[serde(flatten)]
    credentials: Credentials,
    /// The `Authorization: Bearer` token, a person's grant.
    #[serde(default)]
    bearer: Option<String>,
}

/// Answer the assistant's request, when this run is one, and end the run.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var(ASSISTANT_ENV).ok().as_deref() != Some("1") {
        return;
    }
    let (request, body) = read_request();
    let signed_in = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
    // The assistant acts for a person through their session, or through a
    // grant they made; either way it is that person's authority.
    let (actor_id, grant) = match &request.bearer {
        Some(token) => {
            let Some(identity) = &table.identity else { answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED) };
            let (caller, grant) = crate::route_policy::enforce_grant(&session_store(), &identity.role_permissions, &signed_in.as_ir(), MCP_PATH, token, authorization_trace, now_ms())
                .unwrap_or_else(|refusal| answer_policy_refusal(refusal));
            (caller.actor.id, Some(grant))
        }
        None => (authorize(table, &signed_in, &format!("POST {MCP_PATH}"), request.credentials).actor.id, None),
    };
    let Ok(asked) = serde_json::from_slice::<Value>(&body) else {
        answer_envelope(200, answers::error(Value::Null, answers::PARSE_ERROR, "the request is not JSON"));
    };
    let Some(id) = asked.get("id").cloned() else {
        // A notification, such as `notifications/initialized`, has no reply.
        send_answer(crate::sign_in::answers::SignInAnswer { status: 202, location: None, set_cookies: Vec::new(), body: crate::sign_in::answers::SignInBody::Empty });
    };
    // What this assistant may call: offered by the source, within what the
    // person may do now, and, through a grant, named by the grant.
    let callable: Vec<&corvid_abi::assistant_tools::AssistantTool> = table
        .assistant_tools
        .iter()
        .filter(|tool| may_call(table, &actor_id, &tool.name))
        .filter(|tool| grant.as_ref().is_none_or(|grant| grant.mode_for(&tool.name).is_some()))
        .collect();
    let method = asked["method"].as_str().unwrap_or_default();
    let reply = match method {
        "initialize" => answers::result(id, answers::initialize_result(&asked)),
        "ping" => answers::result(id, json!({})),
        "tools/list" => answers::result(
            id,
            json!({
                "tools": callable.iter().map(|tool| json!({
                    "name": tool.name,
                    "description": tool.description,
                    "inputSchema": tool.input_schema,
                })).collect::<Vec<_>>()
            }),
        ),
        "tools/call" => {
            let name = asked["params"]["name"].as_str().unwrap_or_default();
            // An action not offered, or one this person may not call, is
            // unknown: the answer never confirms it exists.
            if !callable.iter().any(|tool| tool.name == name) {
                answers::unknown_tool(id, name)
            } else {
                answer_envelope(
                    501,
                    json!({
                        "error": "assistant_calls_not_built",
                        "detail": format!("an assistant's call to `{name}` runs under `corvid serve` only for now; a built server lists the tools"),
                    }),
                );
            }
        }
        _ => answers::error(id, answers::METHOD_NOT_FOUND, &format!("Method not found: {method}")),
    };
    answer_envelope(200, reply)
}

/// Whether the person meets the action's `requires`, read fresh, without
/// recording a decision: listing is not a call.
fn may_call(table: &RouteTable, actor_id: &str, action: &str) -> bool {
    let Some((_, policy)) = table.actions_with_policy().find(|(entry, _)| entry.name() == action) else { return false };
    let Some(policy) = policy.filter(|policy| policy.as_ir().requires_auth()) else { return true };
    let Some(identity) = &table.identity else { return false };
    let Ok(roles) = session_store().actor_roles(actor_id) else { return false };
    matches!(crate::authorize_route(&roles, &identity.role_permissions, &policy.as_requirement()), crate::RouteAuthzOutcome::Allowed)
}

/// The request's line, then the body the server sent after it, as it
/// arrived.
fn read_request() -> (AssistantRequest, Vec<u8>) {
    use std::io::{BufRead, Read};
    let mut input = std::io::stdin().lock();
    let mut line = String::new();
    input.read_line(&mut line).unwrap_or_else(|error| super::route_runner_exports::stop(format!("the assistant's request could not be read: {error}")));
    let request = serde_json::from_str(line.trim()).unwrap_or_else(|error| super::route_runner_exports::stop(format!("the assistant's request does not read: {error}")));
    let mut body = Vec::new();
    input.read_to_end(&mut body).unwrap_or_else(|error| super::route_runner_exports::stop(format!("the assistant's request's body could not be read: {error}")));
    (request, body)
}
