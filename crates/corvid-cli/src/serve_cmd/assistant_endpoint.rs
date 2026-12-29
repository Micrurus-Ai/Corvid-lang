//! The assistant endpoint (B10-3b): `POST /mcp`, the Model Context
//! Protocol over HTTP, for actions with an `assistants:` line.
//!
//! An assistant acts only inside the person's own signed-in session: the
//! endpoint authenticates as an action call does (session, CSRF for a
//! cookie session), so it can never do what the person could not.
//! `tools/list` returns the offered actions the caller's `requires`
//! allows; any other name is an unknown tool, so the endpoint never
//! confirms an action exists. `tools/call` validates the input through
//! the action's types and records a pending confirmation for that same
//! person; the action runs only when they `POST
//! /__confirmations/<id>/confirm` from the page. A confirmation is the
//! person agreeing to what their own assistant asked, not the approval
//! queue's separate reviewer.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{on, MethodFilter, MethodRouter};
use axum::Json;
use corvid_abi::app_contract::ApplicationContract;
use corvid_ast::HttpMethod;
use corvid_driver::Value;
use corvid_ir::{IrRoutePolicy, IrType};
use corvid_resolve::DefId;
use corvid_runtime::assistant_answers as answers;
use corvid_runtime::assistant_confirmations::{self as confirmations, Asked, Decided};
use corvid_runtime::delegation_grants::Done;
use serde_json::{json, Value as Json_};

use super::actions::{action_label, decode_json_input, execute, execute_confirmed, ActionEndpoint};
use super::{answer_in_its_run, enforce_route_policy, epoch_ms, open_request_run, with_run_header, EnforcedRouteActor, ServeState};

/// Where the assistant endpoint is served.
pub(super) const MCP_PATH: &str = answers::MCP_PATH;

/// An action offered to assistants, with what `tools/list` shows for it.
struct Offered {
    endpoint: Arc<ActionEndpoint>,
    description: String,
    input_schema: Json_,
}

/// The endpoint and the confirmation routes, or none when no action has
/// an `assistants:` line.
pub(super) fn routes(
    catalog: &[Arc<ActionEndpoint>],
    contract: &ApplicationContract,
) -> Vec<(String, MethodRouter<Arc<ServeState>>)> {
    // What `tools/list` shows for each offered action is the shared
    // listing's (`corvid_abi::assistant_tools`), which a built server lists
    // from too.
    let tools = corvid_abi::assistant_tools::offered(contract);
    let offered: Vec<Offered> = catalog
        .iter()
        .filter(|endpoint| endpoint.assistants.is_some())
        .filter_map(|endpoint| {
            let tool = tools.iter().find(|tool| tool.name == endpoint.name)?;
            Some(Offered { endpoint: endpoint.clone(), description: tool.description.clone(), input_schema: tool.input_schema.clone() })
        })
        .collect();
    if offered.is_empty() {
        return Vec::new();
    }
    let offered = Arc::new(offered);
    let mcp = {
        let offered = offered.clone();
        on(MethodFilter::POST, move |State(state): State<Arc<ServeState>>, headers: axum::http::HeaderMap, body: Bytes| {
            let offered = offered.clone();
            async move { handle(&state, &offered, &headers, &body).await }
        })
    };
    let decide = |confirm: bool| {
        let offered = offered.clone();
        on(MethodFilter::POST, move |State(state): State<Arc<ServeState>>, Path(id): Path<String>, headers: axum::http::HeaderMap| {
            let offered = offered.clone();
            async move { decide(&state, &offered, &id, &headers, confirm).await }
        })
    };
    vec![
        (MCP_PATH.to_string(), mcp),
        ("/__confirmations/:id/confirm".to_string(), decide(true)),
        ("/__confirmations/:id/decline".to_string(), decide(false)),
    ]
}

/// Any signed-in person.
pub(super) fn signed_in() -> IrRoutePolicy {
    IrRoutePolicy { authenticated: true, roles: Vec::new(), permissions: Vec::new() }
}

/// Whether this person meets an action's `requires`, read fresh, without
/// recording a decision: listing is not a call.
fn may_call(state: &ServeState, enforced: &EnforcedRouteActor, policy: &IrRoutePolicy) -> bool {
    if !policy.requires_auth() {
        return true;
    }
    let Some(ctx) = &state.auth_context else { return false };
    let Ok(roles) = ctx.auth.actor_roles(&enforced.actor.id) else { return false };
    let requirement = corvid_runtime::RoutePolicyRequirement {
        authenticated: policy.authenticated,
        roles: policy.roles.clone(),
        permissions: policy.permissions.clone(),
    };
    matches!(
        corvid_runtime::authorize_route(&roles, &ctx.role_permissions, &requirement),
        corvid_runtime::RouteAuthzOutcome::Allowed
    )
}

async fn handle(state: &Arc<ServeState>, offered: &[Offered], headers: &axum::http::HeaderMap, body: &[u8]) -> Response {
    // The assistant acts for a person through their session, or through a
    // grant they made (B11-3); either way it is that person's authority.
    let (enforced, grant) = match super::enforce_grant(state, &signed_in(), MCP_PATH, headers) {
        Some(Ok((enforced, grant))) => (enforced, Some(grant)),
        Some(Err(refused)) => return refused,
        None => match enforce_route_policy(state, &signed_in(), HttpMethod::Post, MCP_PATH, headers) {
            Ok(enforced) => (enforced, None),
            Err(refused) => return refused,
        },
    };
    let answers::Asked { request, repeated_arguments } = match answers::read_request(body) {
        Ok(asked) => asked,
        Err(refused) => return Json(refused).into_response(),
    };
    let id = request.get("id").cloned();
    let method = request["method"].as_str().unwrap_or_default();
    let Some(id) = id else {
        // A notification, such as `notifications/initialized`, has no reply.
        return StatusCode::ACCEPTED.into_response();
    };
    // What this assistant may call: offered by the source, within what the
    // person may do now, and, through a grant, named by the grant.
    let callable: Vec<&Offered> = offered
        .iter()
        .filter(|o| may_call(state, &enforced, &o.endpoint.policy))
        .filter(|o| grant.as_ref().is_none_or(|g| g.mode_for(&o.endpoint.name).is_some()))
        .collect();
    match method {
        "initialize" => rpc_result(id, answers::initialize_result(&request)),
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(
            id,
            json!({
                "tools": callable.iter().map(|o| json!({
                    "name": o.endpoint.name,
                    "description": o.description,
                    "inputSchema": o.input_schema,
                })).collect::<Vec<_>>()
            }),
        ),
        "tools/call" => {
            let name = request["params"]["name"].as_str().unwrap_or_default();
            // An action not offered, or one this person may not call, is
            // unknown: the answer never confirms it exists.
            let Some(tool) = callable.iter().find(|o| o.endpoint.name == name) else {
                return Json(answers::unknown_tool(id, name)).into_response();
            };
            let arguments = request["params"].get("arguments").cloned().unwrap_or_else(|| json!({}));
            if let Some(refused) = answers::arguments_given_twice(&repeated_arguments, tool.endpoint.whole_input.is_some()) {
                return rpc_result(id, refused);
            }
            // What the assistant says about its call, from the call's
            // `_meta`, never its arguments: kept on the person's record and
            // in the trace as its words, and decided by nowhere.
            let said = answers::assistant_said(&request["params"]);
            let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
            let inputs = match decode_json_input(&tool.endpoint, &arguments, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
                Ok(inputs) => inputs,
                Err(refused) => return rpc_result(id, answers::refused_tool(&refused, "the input was refused")),
            };
            // `assistants: allow` (B11): inside the person's own session the
            // assistant runs the action without asking each time. The
            // action's `requires` is checked fresh, as for a confirmed
            // call, and an `approve` inside it still waits for its
            // reviewer. Every other call waits for the person to confirm.
            // Through a grant, the grant must also name it at `allow`.
            let source_allows = tool.endpoint.assistants.as_ref().is_some_and(|line| line.mode == corvid_ast::AssistantMode::Allow);
            let grant_allows = grant
                .as_ref()
                .is_none_or(|g| g.mode_for(&tool.endpoint.name) == Some(corvid_runtime::DelegationMode::Allow));
            if !(source_allows && grant_allows) {
                let (answer, opened) = propose(state, tool, &enforced, inputs, grant.as_ref(), said.as_deref());
                return with_run_header(state, &opened, rpc_result(id, answer));
            }
            // The action's own `requires`, checked fresh as the call runs.
            let checked = match &grant {
                Some(_) => super::enforce_grant(state, &tool.endpoint.policy, &tool.endpoint.path, headers)
                    .expect("the request carried a grant")
                    .map(|(enforced, _)| enforced),
                None if tool.endpoint.policy.requires_auth() => {
                    enforce_route_policy(state, &tool.endpoint.policy, HttpMethod::Post, &tool.endpoint.path, headers)
                }
                None => Ok(enforced),
            };
            let enforced = match checked {
                Ok(enforced) => enforced,
                Err(refused) => return refused,
            };
            let mut surface = match &grant {
                Some(g) => json!({ "surface": "assistant", "mode": "allow", "delegation": g.id, "label": g.label }),
                None => json!({ "surface": "assistant", "mode": "allow" }),
            };
            if let Some(said) = &said {
                surface["assistant_said"] = json!(said);
            }
            let answer = execute(state, &tool.endpoint, Some(&enforced), inputs, surface).await;
            rpc_result(id, tool_result(&tool.endpoint.name, answer).await)
        }
        _ => rpc_error(id, answers::METHOD_NOT_FOUND, &format!("Method not found: {method}")),
    }
}

/// An action's answer as an MCP tool result, in the shared words
/// ([`answers::tool_result`]).
async fn tool_result(action: &str, answer: Response) -> Json_ {
    let status = answer.status().as_u16();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap_or_default();
    answers::tool_result(action, status, &body)
}

/// Hold the call for this person, through the shared holding a built
/// server uses too ([`confirmations::hold`]), and say what happens next.
fn propose(
    state: &ServeState,
    tool: &Offered,
    enforced: &EnforcedRouteActor,
    inputs: Vec<Value>,
    grant: Option<&corvid_runtime::DelegationRecord>,
    said: Option<&str>,
) -> (Json_, corvid_driver::Runtime) {
    let asked = Asked {
        id: crate::serve_auth::pkce::random_token(),
        action: &tool.endpoint.name,
        tenant_id: &enforced.actor.tenant_id,
        actor_id: &enforced.actor.id,
        shown_inputs: super::activity_log::inputs_json(state, &tool.endpoint, &inputs),
        // The request waits in the durable store, so a restart does not
        // lose it; its inputs are kept as the action's own input decoder
        // reads them back.
        kept_inputs: stored_inputs(state, &tool.endpoint, &inputs),
        grant: grant.map(|grant| (grant.id.as_str(), grant.label.as_str())),
        now_ms: epoch_ms(),
    };
    let (answer, done) = confirmations::hold_saying(&state.activity, asked, said);
    // The held call is a run of its own, holding its request and that it
    // was proposed, where a built server records it.
    let opened = open_request_run(state, &action_label(&tool.endpoint));
    report(&opened, done);
    (answer, opened)
}

/// The person confirms or declines their assistant's call. Only the same
/// person in the same tenant may; anyone else leaves it waiting.
async fn decide(
    state: &Arc<ServeState>,
    offered: &[Offered],
    id: &str,
    headers: &axum::http::HeaderMap,
    confirm: bool,
) -> Response {
    let path = format!("/__confirmations/{id}");
    let enforced = match enforce_route_policy(state, &signed_in(), HttpMethod::Post, &path, headers) {
        Ok(enforced) => enforced,
        Err(refused) => return refused,
    };
    let unknown = || (StatusCode::NOT_FOUND, Json(json!({ "error": "unknown_confirmation" }))).into_response();
    // Deciding needs the session store, which signing in above has.
    let Some(ctx) = &state.auth_context else { return unknown() };
    let (decided, done) = confirmations::decide(&state.activity, &ctx.auth, id, &enforced.actor.id, &enforced.actor.tenant_id, confirm, epoch_ms());
    let traces = reported_failures(done);
    let pending = match decided {
        Decided::Answered(answer) => {
            let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            let response = match answer.body {
                Some(body) => (status, Json(body)).into_response(),
                None => status.into_response(),
            };
            // A call declined, past its time or under an ended grant is
            // ended by this request, so this request's run records why, as
            // a built server's deciding runner records it.
            return answer_in_its_run(state, decision_label(confirm), traces, response);
        }
        Decided::Run(pending) => pending,
    };
    // A confirmed call's confirmation is traced in the call's own run,
    // below; the shared deciding traces nothing else for it.
    debug_assert!(traces.is_empty(), "a confirmed call is traced in its run");
    let did_not_run = |reason: &str| {
        if let Some(error) = confirmations::did_not_run(&state.activity, pending.activity.as_deref(), reason, epoch_ms()) {
            eprintln!("corvid serve: the activity store failed: {error}");
        }
    };
    let Some(tool) = offered.iter().find(|o| o.endpoint.name == pending.action) else {
        did_not_run("the action is no longer offered to assistants");
        return unknown();
    };
    let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let inputs = match crate::action_calls::decode_json_input(&tool.endpoint, &pending.inputs, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
        Ok(inputs) => inputs,
        Err(refused) => {
            did_not_run("its inputs no longer read as the action's");
            return (StatusCode::CONFLICT, Json(refused)).into_response();
        }
    };
    // The action's own `requires` is checked again, fresh, as the call runs.
    let enforced = if tool.endpoint.policy.requires_auth() {
        match enforce_route_policy(state, &tool.endpoint.policy, HttpMethod::Post, &tool.endpoint.path, headers) {
            Ok(enforced) => enforced,
            Err(refused) => {
                did_not_run("the person may no longer call it");
                return refused;
            }
        }
    } else {
        enforced
    };
    let confirmation = confirmations::trace(id, &pending.action, &pending.actor_id, "confirmed");
    let mut trace = json!({ "surface": "assistant", "confirmation": id });
    if let Some(entry) = &pending.activity {
        trace["activity"] = json!(entry);
    }
    execute_confirmed(state, &tool.endpoint, &enforced, inputs, trace, confirmation).await
}

/// The action's inputs as its own input decoder reads them: the whole-input
/// record itself, or an object with one field per parameter.
fn stored_inputs(state: &ServeState, endpoint: &ActionEndpoint, inputs: &[Value]) -> Json_ {
    let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let encode = |value: &Value, ty: &corvid_types::Type| corvid_vm::encode_public_json(value, ty, &types_by_id).unwrap_or(Json_::Null);
    if endpoint.whole_input.is_some() {
        if let (Some(value), Some((_, ty))) = (inputs.first(), endpoint.params.first()) {
            return encode(value, ty);
        }
    }
    let fields = endpoint.params.iter().zip(inputs).map(|((name, ty), value)| (name.clone(), encode(value, ty))).collect();
    Json_::Object(fields)
}

/// Trace what the shared holding or deciding did, and report a record that
/// could not be written, on `runtime`.
fn report(runtime: &corvid_driver::Runtime, done: Done) {
    for (event, trace) in reported_failures(done) {
        runtime.emit_host_event(event, trace);
    }
}

/// Report each record the shared holding or deciding could not write, and
/// hand back what it traced, to record in the request's run.
fn reported_failures(done: Done) -> Vec<(&'static str, Json_)> {
    for failure in done.store_failures {
        eprintln!("corvid serve: the activity store failed: {failure}");
    }
    done.traces
}

/// The run a person's decision on a held call is recorded under: the
/// decision's own route, with the held call named in its events.
fn decision_label(confirm: bool) -> &'static str {
    if confirm {
        "POST /__confirmations/{id}/confirm"
    } else {
        "POST /__confirmations/{id}/decline"
    }
}

fn rpc_result(id: Json_, result: Json_) -> Response {
    Json(answers::result(id, result)).into_response()
}

fn rpc_error(id: Json_, code: i64, message: &str) -> Response {
    Json(answers::error(id, code, message)).into_response()
}
