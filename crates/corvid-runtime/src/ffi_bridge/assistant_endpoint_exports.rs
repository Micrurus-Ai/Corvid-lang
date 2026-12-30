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
//! through a grant only those the grant names. A call the source and any
//! grant allow without asking is run by the server: the runner ends with
//! [`RUN_ACTION_EXIT`] and the action and its input on standard output, the
//! server runs the action's own route for the caller, marked as the
//! assistant's, and starts the runner once more with that answer
//! ([`Answered`]), which it turns into the tool result `corvid serve` gives.
//! A call that waits for the person's confirmation is held the same way:
//! the server runs the action's route with the call marked to be held,
//! which checks the input and keeps the request for the person. The person
//! decides it at `POST /__confirmations/<id>/confirm` or `/decline`, which
//! the server hands here too ([`Decide`]); a confirmed call is run by the
//! server through the action's route again, continuing its history entry
//! (`docs/proposals/built-servers-serve-assistants.md`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::route_runner_exports::{answer_envelope, answer_policy_refusal, authorization_trace, authorize, now_ms, send_answer, session_store, Credentials, PolicyEntry, RouteTable, RUN_ACTION_EXIT};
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
    /// The answer of an action the server ran at this runner's word, to be
    /// turned into the assistant's tool result. Set by the server alone.
    #[serde(default)]
    answered: Option<Answered>,
    /// The person's decision on a held call, at
    /// `/__confirmations/<id>/confirm` or `/decline`.
    #[serde(default)]
    decide: Option<Decide>,
}

/// The person's decision on their assistant's held call.
#[derive(Deserialize)]
struct Decide {
    id: String,
    confirm: bool,
}

/// A call the person confirmed, as the server runs it: the confirmation,
/// and the history entry it continues.
#[derive(Serialize, Deserialize, Clone)]
pub struct ConfirmedCall {
    pub id: String,
    pub activity: Option<String>,
}

/// What the runner asks the server to run, printed with
/// [`RUN_ACTION_EXIT`]: the action, its input as the assistant sent it, and
/// the JSON-RPC request it answers.
#[derive(Serialize, Deserialize)]
pub struct RunAction {
    pub action: String,
    pub arguments: Value,
    pub rpc_id: Value,
    /// The confirmation to hold the call under, in place of running it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
    /// The person's confirmation the call runs under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed: Option<ConfirmedCall>,
    /// What the assistant said about its call
    /// ([`crate::assistant_answers::assistant_said`]), already cut to its
    /// limit and cleaned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

/// The answer of the action the server ran, handed back to the runner.
#[derive(Serialize, Deserialize)]
pub struct Answered {
    pub action: String,
    pub rpc_id: Value,
    pub status: u16,
    /// The answer's body as text, as the action's route sent it.
    pub body: String,
    /// Whether the call was held for the person, which answers with what the
    /// assistant is told.
    #[serde(default)]
    pub held: bool,
    /// The confirmation a refused confirmed call ran under.
    #[serde(default)]
    pub confirmed: Option<ConfirmedCall>,
    /// Whether the action's route refused the caller.
    #[serde(default)]
    pub caller_refused: bool,
}

/// Answer the assistant's request, when this run is one, and end the run.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var(ASSISTANT_ENV).ok().as_deref() != Some("1") {
        return;
    }
    let (request, body) = read_request();
    // The action the server ran is answered as a tool result; the caller
    // was checked when the call was asked, and by the action's route.
    if let Some(answered) = request.answered {
        relay(answered);
    }
    if let Some(decision) = request.decide {
        decide(table, &decision, request.credentials);
    }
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
    let answers::Asked { request: asked, repeated_arguments } = answers::read_request(&body).unwrap_or_else(|refused| answer_envelope(200, refused));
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
            let Some(tool) = callable.iter().find(|tool| tool.name == name) else {
                answer_envelope(200, answers::unknown_tool(id, name));
            };
            // Without asking, only where both the source and any grant say
            // `allow`; every other call waits for the person.
            let grant_allows = grant.as_ref().is_none_or(|grant| grant.mode_for(&tool.name) == Some(crate::DelegationMode::Allow));
            let arguments = asked["params"].get("arguments").cloned().unwrap_or_else(|| json!({}));
            let whole = table.actions_with_policy().any(|(entry, _)| entry.name() == tool.name && entry.takes_one_record());
            if let Some(refused) = answers::arguments_given_twice(&repeated_arguments, whole) {
                answer_envelope(200, answers::result(id, refused));
            }
            let hold = (!(tool.allows && grant_allows)).then(crate::sign_in::pkce::random_token);
            // What the assistant says about its call, from the call's
            // `_meta`, never its arguments, by the rule `corvid serve`
            // reads it with: kept on the person's record and in the trace
            // as its words, and decided by nowhere.
            let said = answers::assistant_said(&asked["params"]);
            run_action(&RunAction { action: tool.name.clone(), arguments, rpc_id: id, hold, confirmed: None, said })
        }
        _ => answers::error(id, answers::METHOD_NOT_FOUND, &format!("Method not found: {method}")),
    };
    answer_envelope(200, reply)
}

/// What the assistant or the person is answered, from the answer of the
/// action the server ran.
fn relay(answered: Answered) -> ! {
    // A held call answers with what the assistant is told.
    if answered.held && answered.status == 200 {
        let told = serde_json::from_str(&answered.body).unwrap_or(Value::Null);
        answer_envelope(200, answers::result(answered.rpc_id, told));
    }
    // A confirmed call the route refused did not run, and its entry says
    // why, as under `corvid serve`: the person, or the inputs it was held
    // with, which are answered as a conflict.
    if let Some(confirmed) = &answered.confirmed {
        let body: Value = serde_json::from_str(&answered.body).unwrap_or(Value::Null);
        let (status, reason) = if answered.caller_refused {
            (answered.status, "the person may no longer call it")
        } else {
            (409, "its inputs no longer read as the action's")
        };
        did_not_run(confirmed, reason);
        answer_envelope(status, body);
    }
    answer_envelope(200, answers::result(answered.rpc_id, answers::tool_result(&answered.action, answered.status, answered.body.as_bytes())))
}

/// The person decides their assistant's held call, by the code `corvid
/// serve` decides it with. Only the person it was asked of may decide.
fn decide(table: &RouteTable, decision: &Decide, credentials: Credentials) -> ! {
    let signed_in = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
    let caller = authorize(table, &signed_in, &format!("POST /__confirmations/{}", decision.id), credentials);
    let store = super::action_endpoint_exports::activity_store().unwrap_or_else(|error| super::route_runner_exports::stop(error));
    let (decided, done) = crate::assistant_confirmations::decide(&store, &session_store(), &decision.id, &caller.actor.id, &caller.actor.tenant_id, decision.confirm, now_ms());
    told(if decision.confirm { "/__confirmations/{id}/confirm" } else { "/__confirmations/{id}/decline" }, done);
    let pending = match decided {
        crate::assistant_confirmations::Decided::Answered(answer) => answer_envelope(answer.status, answer.body.unwrap_or(Value::Null)),
        crate::assistant_confirmations::Decided::Run(pending) => pending,
    };
    let confirmed = ConfirmedCall { id: pending.id.clone(), activity: pending.activity.clone() };
    if !table.assistant_tools.iter().any(|tool| tool.name == pending.action) {
        did_not_run(&confirmed, "the action is no longer offered to assistants");
        answer_envelope(404, json!({ "error": "unknown_confirmation" }));
    }
    // What the assistant said was kept on the entry when the call was held.
    run_action(&RunAction { action: pending.action, arguments: pending.inputs, rpc_id: Value::Null, hold: None, confirmed: Some(confirmed), said: None })
}

/// Record that a confirmed call did not run, and why.
fn did_not_run(confirmed: &ConfirmedCall, reason: &str) {
    let Ok(store) = super::action_endpoint_exports::activity_store() else { return };
    if let Some(failure) = crate::assistant_confirmations::did_not_run(&store, confirmed.activity.as_deref(), reason, now_ms()) {
        say!("corvid: the activity store failed: {failure}");
    }
}

/// Trace what a decision at `route` did in a run of its request, and
/// report a record that could not be written.
fn told(route: &str, done: crate::delegation_grants::Done) {
    super::route_runner_exports::record_in_its_run("POST", route, done.traces);
    for failure in done.store_failures {
        say!("corvid: the activity store failed: {failure}");
    }
}

/// Ask the server to run the action, and end the run.
fn run_action(asked: &RunAction) -> ! {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(serde_json::to_string(asked).unwrap_or_default().as_bytes());
    let _ = out.flush();
    super::process_end::end_process(RUN_ACTION_EXIT)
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
