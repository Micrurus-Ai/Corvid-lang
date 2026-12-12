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
use serde_json::{json, Value as Json_};

use super::actions::{decode_json_input, execute, ActionEndpoint};
use super::{auth_error, enforce_route_policy, epoch_ms, EnforcedRouteActor, ServeState};

/// Where the assistant endpoint is served.
pub(super) const MCP_PATH: &str = "/mcp";
/// How long a pending confirmation waits for the person. Fixed: a short
/// window only removes risk, and a longer one is a decision for
/// on-behalf-of authority (B11).
const CONFIRMATION_WINDOW_MS: u64 = 15 * 60 * 1000;


/// A tool's input schema, from an action's.
///
/// The Model Context Protocol says a tool's input schema is an object
/// schema at its top level, and a model's provider refuses a tool whose
/// schema is only a reference (`input_schema.type: Field required`). An
/// action that takes one record is described as a `$ref` to that record,
/// so here the record's own schema takes the reference's place.
///
/// What the schema refers to further down (a record inside the record, a
/// choice) is carried in `$defs`, where JSON Schema keeps definitions and
/// where a model's provider looks for them. The application's contract
/// keeps them under `components/schemas`, which is OpenAPI's place; a
/// reference there is not followed by a provider, and a model left
/// without a field's shape guesses it (the measure's pilot saw a choice
/// sent as text holding JSON). Only the definitions the tool reaches are
/// carried, so a tool's description does not grow with the application.
fn tool_input_schema(mut schema: Json_, components: &Json_) -> Json_ {
    const IN_THE_CONTRACT: &str = "#/components/schemas/";
    let named = schema
        .get("$ref")
        .and_then(|reference| reference.as_str())
        .and_then(|reference| reference.strip_prefix(IN_THE_CONTRACT))
        .and_then(|name| components["schemas"].get(name));
    if let Some(record) = named {
        schema = record.clone();
    }
    // Point each reference at `$defs`, and note the name it reaches.
    fn repoint(at: &mut Json_, reached: &mut Vec<String>) {
        match at {
            Json_::Object(fields) => {
                if let Some(Json_::String(reference)) = fields.get_mut("$ref") {
                    if let Some(name) = reference.strip_prefix(IN_THE_CONTRACT) {
                        let name = name.to_string();
                        *reference = format!("#/$defs/{name}");
                        reached.push(name);
                    }
                }
                fields.values_mut().for_each(|value| repoint(value, reached));
            }
            Json_::Array(items) => items.iter_mut().for_each(|item| repoint(item, reached)),
            _ => {}
        }
    }
    let mut waiting = Vec::new();
    repoint(&mut schema, &mut waiting);
    let mut carried = serde_json::Map::new();
    while let Some(name) = waiting.pop() {
        if carried.contains_key(&name) {
            continue;
        }
        let Some(definition) = components["schemas"].get(&name) else { continue };
        let mut definition = definition.clone();
        repoint(&mut definition, &mut waiting);
        carried.insert(name, definition);
    }
    if !carried.is_empty() {
        schema["$defs"] = Json_::Object(carried);
    }
    schema
}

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
    let components = json!({ "schemas": corvid_abi::openapi::component_schemas(&contract.types) });
    let offered: Vec<Offered> = catalog
        .iter()
        .filter_map(|endpoint| {
            let line = endpoint.assistants.as_ref()?;
            let action = contract.actions.iter().find(|a| a.callable.name == endpoint.name)?;
            let input_schema = tool_input_schema(corvid_abi::openapi::action_input_schema(action), &components);
            // A retired action tells the assistant why and what to prefer
            // (retired declarations RD-2).
            let description = match &action.retired {
                Some(reason) => format!("{} This action is retired: {reason}", line.description),
                None => line.description.clone(),
            };
            Some(Offered { endpoint: endpoint.clone(), description, input_schema })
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
    let Ok(request) = serde_json::from_slice::<Json_>(body) else {
        return rpc_error(Json_::Null, -32700, "the request is not JSON");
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
        "initialize" => rpc_result(id, crate::mcp_protocol::initialize_result(&request)),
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
                return rpc_error(id, -32602, &format!("Unknown tool: {name}"));
            };
            let arguments = request["params"].get("arguments").cloned().unwrap_or_else(|| json!({}));
            let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
            let inputs = match decode_json_input(&tool.endpoint, &arguments, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
                Ok(inputs) => inputs,
                Err(refused) => {
                    let detail = refused["detail"].as_str().unwrap_or("the input was refused").to_string();
                    return rpc_result(id, json!({ "isError": true, "content": [{ "type": "text", "text": detail }], "structuredContent": refused }));
                }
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
                return rpc_result(id, propose(state, tool, &enforced, inputs, grant.as_ref()));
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
            let surface = match &grant {
                Some(g) => json!({ "surface": "assistant", "mode": "allow", "delegation": g.id, "label": g.label }),
                None => json!({ "surface": "assistant", "mode": "allow" }),
            };
            let answer = execute(state, &tool.endpoint, Some(&enforced), inputs, surface).await;
            rpc_result(id, tool_result(&tool.endpoint.name, answer).await)
        }
        _ => rpc_error(id, -32601, &format!("Method not found: {method}")),
    }
}

/// An action's answer as an MCP tool result: its value on success, the
/// approval it waits for when an `approve` inside it queued one, and a
/// tool error naming the refusal otherwise.
async fn tool_result(action: &str, answer: Response) -> Json_ {
    let status = answer.status();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap_or_default();
    let value: Json_ = serde_json::from_slice(&body).unwrap_or(Json_::Null);
    if status == StatusCode::ACCEPTED {
        return json!({
            "content": [{ "type": "text", "text": format!("`{action}` is waiting for an approval before it runs.") }],
            "structuredContent": { "status": "approval_required", "approval": value },
        });
    }
    if status.is_success() {
        return json!({
            "content": [{ "type": "text", "text": value.to_string() }],
            "structuredContent": { "status": "done", "result": value },
        });
    }
    let detail = value["detail"].as_str().or_else(|| value["error"].as_str()).unwrap_or("the action did not run").to_string();
    json!({ "isError": true, "content": [{ "type": "text", "text": detail }], "structuredContent": value })
}

/// Record a pending confirmation for this person and say what happens next.
fn propose(
    state: &ServeState,
    tool: &Offered,
    enforced: &EnforcedRouteActor,
    inputs: Vec<Value>,
    grant: Option<&corvid_runtime::DelegationRecord>,
) -> Json_ {
    let now = epoch_ms();
    let id = crate::serve_auth::pkce::random_token();
    // The request is the person's history from now: who asked, and that it
    // waits for them.
    let requested = corvid_runtime::activity::RequestedBy::Assistant {
        delegation: grant.map(|grant| grant.id.clone()),
        label: grant.map(|grant| grant.label.clone()),
    };
    let activity = super::activity_log::begin(state, &tool.endpoint, enforced, &inputs, requested);
    let expires_ms = now + CONFIRMATION_WINDOW_MS;
    if let Some(entry) = &activity {
        // The person's page decides it from their history, so the entry
        // names the request while it waits.
        let pending = corvid_runtime::activity::Confirmation {
            status: "pending".into(),
            by: None,
            at_ms: None,
            id: Some(id.clone()),
            expires_ms: Some(expires_ms),
        };
        if let Err(error) = state.activity.set_confirmation(entry, &pending) {
            eprintln!("corvid serve: the activity store failed: {error}");
        }
    }
    // The request waits in the durable store (agent activity AA-1b), so a
    // restart does not lose it; its inputs are kept as the action's own
    // input decoder reads them back.
    let waiting = corvid_runtime::activity::WaitingConfirmation {
        id: id.clone(),
        action: tool.endpoint.name.clone(),
        tenant_id: enforced.actor.tenant_id.clone(),
        actor_id: enforced.actor.id.clone(),
        inputs: stored_inputs(state, &tool.endpoint, &inputs),
        expires_ms,
        activity,
        delegation: grant.map(|grant| grant.id.clone()),
    };
    if let Err(error) = state.activity.hold_confirmation(&waiting) {
        eprintln!("corvid serve: the activity store failed: {error}");
        return json!({ "isError": true, "content": [{ "type": "text", "text": "the request could not be kept for confirmation" }] });
    }
    trace_confirmation(state, &id, &tool.endpoint.name, &enforced.actor.id, "proposed");
    json!({
        "content": [{ "type": "text", "text": format!(
            "`{}` waits for the person you act for to confirm it in the page; it expires in 15 minutes.",
            tool.endpoint.name
        ) }],
        "structuredContent": {
            "status": "confirmation_required",
            "confirmation_id": id,
            "confirm": format!("/__confirmations/{id}/confirm"),
            "decline": format!("/__confirmations/{id}/decline"),
        },
    })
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
    let pending = match state.activity.waiting_confirmation(id) {
        Ok(Some(waiting)) => waiting,
        Ok(None) => return unknown(),
        Err(error) => {
            eprintln!("corvid serve: the activity store failed: {error}");
            return unknown();
        }
    };
    if pending.actor_id != enforced.actor.id || pending.tenant_id != enforced.actor.tenant_id {
        return auth_error(StatusCode::FORBIDDEN, "only the person the assistant acts for may decide");
    }
    // A decision ends the request once: of two at the same moment, one goes on.
    if !matches!(state.activity.end_confirmation(id), Ok(true)) {
        return unknown();
    }
    if pending.expires_ms <= epoch_ms() {
        trace_confirmation(state, id, &pending.action, &pending.actor_id, "expired");
        super::activity_log::decided(state, pending.activity.as_deref(), &pending.actor_id, "expired");
        return (StatusCode::GONE, Json(json!({ "error": "confirmation_expired" }))).into_response();
    }
    // B11-4: a request made under a grant that has since expired is not
    // theirs to confirm any more. (Revoking a grant ends its requests at
    // once, `drop_confirmations_under`.)
    if let Some(delegation) = &pending.delegation {
        let live = state
            .auth_context
            .as_ref()
            .and_then(|ctx| ctx.auth.get_delegation(delegation).ok().flatten())
            .is_some_and(|grant| grant.is_live(epoch_ms()));
        if !live {
            trace_confirmation(state, id, &pending.action, &pending.actor_id, "revoked");
            super::activity_log::decided(state, pending.activity.as_deref(), &pending.actor_id, "revoked");
            return (StatusCode::GONE, Json(json!({ "error": "grant_revoked" }))).into_response();
        }
    }
    if !confirm {
        trace_confirmation(state, id, &pending.action, &pending.actor_id, "declined");
        super::activity_log::decided(state, pending.activity.as_deref(), &pending.actor_id, "declined");
        return Json(json!({ "status": "declined" })).into_response();
    }
    // The person decided, and the request is spent: whatever stops it below
    // is the result, never a request still waiting for them.
    super::activity_log::decided(state, pending.activity.as_deref(), &pending.actor_id, "confirmed");
    let Some(tool) = offered.iter().find(|o| o.endpoint.name == pending.action) else {
        super::activity_log::refused(state, pending.activity.as_deref(), "the action is no longer offered to assistants");
        return unknown();
    };
    let types_by_id: HashMap<DefId, &IrType> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let inputs = match crate::action_calls::decode_json_input(&tool.endpoint, &pending.inputs, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
        Ok(inputs) => inputs,
        Err(refused) => {
            super::activity_log::refused(state, pending.activity.as_deref(), "its inputs no longer read as the action's");
            return (StatusCode::CONFLICT, Json(refused)).into_response();
        }
    };
    // The action's own `requires` is checked again, fresh, as the call runs.
    let enforced = if tool.endpoint.policy.requires_auth() {
        match enforce_route_policy(state, &tool.endpoint.policy, HttpMethod::Post, &tool.endpoint.path, headers) {
            Ok(enforced) => enforced,
            Err(refused) => {
                super::activity_log::refused(state, pending.activity.as_deref(), "the person may no longer call it");
                return refused;
            }
        }
    } else {
        enforced
    };
    trace_confirmation(state, id, &pending.action, &pending.actor_id, "confirmed");
    let mut trace = json!({ "surface": "assistant", "confirmation": id });
    if let Some(entry) = &pending.activity {
        trace["activity"] = json!(entry);
    }
    execute(state, &tool.endpoint, Some(&enforced), inputs, trace).await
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

/// B11-4: the person revoked `delegation`, so every request their
/// assistant made under it and that still waits is ended now, recorded as
/// revoked in their history and the trace. Its confirm link then answers
/// as any decided request does.
pub(super) fn drop_confirmations_under(state: &ServeState, delegation: &str) -> Result<(), String> {
    for pending in state.activity.end_confirmations_under(delegation).map_err(|e| e.to_string())? {
        trace_confirmation(state, &pending.id, &pending.action, &pending.actor_id, "revoked");
        super::activity_log::decided(state, pending.activity.as_deref(), &pending.actor_id, "revoked");
    }
    Ok(())
}

fn trace_confirmation(state: &ServeState, id: &str, action: &str, actor: &str, status: &str) {
    state.runtime.emit_host_event(
        "assistant.confirmation",
        json!({ "confirmation": id, "action": action, "actor": actor, "status": status }),
    );
}

fn rpc_result(id: Json_, result: Json_) -> Response {
    Json(crate::mcp_protocol::result(id, result)).into_response()
}

fn rpc_error(id: Json_, code: i64, message: &str) -> Response {
    Json(crate::mcp_protocol::error(id, code, message)).into_response()
}
