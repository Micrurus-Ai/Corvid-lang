//! A built server's grant routes: `POST /__delegations`,
//! `GET /__delegations` and `DELETE /__delegations/<id>`, where a person
//! grants an assistant some of their actions and takes the grant back.
//!
//! The server hands each to its runner, with [`DELEGATIONS_ENV`] set, the
//! request on one line of standard input and its body after it. The runner
//! checks the caller as every signed-in route is checked, then answers from
//! `crate::delegation_grants`, the code `corvid serve` answers with, against
//! the one session store both servers keep grants in.

use serde::Deserialize;

use super::action_endpoint_exports::activity_store;
use super::route_runner_exports::{answer_envelope, answer_policy_refusal, authorize, now_ms, session_store, stop, Credentials, PolicyEntry, RouteTable};
use crate::delegation_grants::{self as grants, Answer, Done, Granter, OfferedAction, DELEGATIONS_PATH};

/// Set, to `1`, on a runner started to answer a grant route.
pub const DELEGATIONS_ENV: &str = "CORVID_DELEGATIONS";

/// A grant request, as the server hands it over.
#[derive(Deserialize)]
struct DelegationsRequest {
    /// `list`, `create` or `revoke`.
    action: String,
    /// The grant, for `revoke`.
    #[serde(default)]
    id: Option<String>,
    #[serde(flatten)]
    credentials: Credentials,
}

/// Answer the grant request, when this run is one, and end the run.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var(DELEGATIONS_ENV).ok().as_deref() != Some("1") {
        return;
    }
    let (request, body) = read_request();
    // The server hands these over only when the source declares the cap,
    // which only an `identity` block can.
    let Some(identity) = table.identity.as_ref() else {
        answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED);
    };
    let cap_secs = identity
        .delegation_cap_secs()
        .unwrap_or_else(|| stop("internal compiler error: a grant route was handed to a program that declares no `delegation: up_to`".into()));
    let signed_in = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
    let store = session_store();
    match request.action.as_str() {
        "list" => {
            let caller = authorize(table, &signed_in, &format!("GET {DELEGATIONS_PATH}"), request.credentials);
            let (answer, done) = grants::list(&store, &caller.actor.id, now_ms());
            answered(("GET", DELEGATIONS_PATH.to_string()), answer, done)
        }
        "create" => {
            let caller = authorize(table, &signed_in, &format!("POST {DELEGATIONS_PATH}"), request.credentials);
            let offered = table.offered_actions();
            let granter = Granter { actor_id: &caller.actor.id, tenant_id: &caller.actor.tenant_id };
            let (answer, done) = grants::create(&store, &identity.role_permissions, &offered, cap_secs, granter, &body, now_ms());
            answered(("POST", DELEGATIONS_PATH.to_string()), answer, done)
        }
        "revoke" => {
            let id = request.id.unwrap_or_else(|| stop("internal compiler error: a grant revoke names no grant".into()));
            let caller = authorize(table, &signed_in, &format!("DELETE {DELEGATIONS_PATH}/{id}"), request.credentials);
            let activity = activity_store().unwrap_or_else(|error| stop(error));
            let (answer, done) = grants::revoke(&store, &activity, &id, &caller.actor.id, now_ms());
            answered(("DELETE", format!("{DELEGATIONS_PATH}/{{id}}")), answer, done)
        }
        other => stop(format!("internal compiler error: no grant request `{other}`")),
    }
}

/// The request's line, then the body the server sent after it, as it
/// arrived.
fn read_request() -> (DelegationsRequest, Vec<u8>) {
    use std::io::{BufRead, Read};
    let mut input = std::io::stdin().lock();
    let mut line = String::new();
    input.read_line(&mut line).unwrap_or_else(|error| stop(format!("the grant request could not be read: {error}")));
    let request = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the grant request does not read: {error}")));
    let mut body = Vec::new();
    input.read_to_end(&mut body).unwrap_or_else(|error| stop(format!("the grant request's body could not be read: {error}")));
    (request, body)
}

/// Trace what the request to `route` (its method, and the route as
/// declared) did in a run of its own, say in the log why any store failed,
/// and answer.
fn answered((method, route): (&str, String), answer: Answer, done: Done) -> ! {
    super::route_runner_exports::record_in_its_run(method, &route, done.traces);
    for failure in done.store_failures {
        say!("corvid server: {method} {route} failed (store_failed): {failure}");
    }
    match answer.body {
        Some(body) => answer_envelope(answer.status, body),
        None => super::route_runner_exports::send_answer(crate::sign_in::answers::SignInAnswer {
            status: answer.status,
            location: None,
            set_cookies: Vec::new(),
            body: crate::sign_in::answers::SignInBody::Empty,
        }),
    }
}

impl RouteTable {
    /// The actions the source offers to assistants, as a grant is checked
    /// against them.
    fn offered_actions(&self) -> Vec<OfferedAction> {
        self.actions_with_policy()
            .filter_map(|(action, policy)| {
                let mode = action.assistants()?;
                Some(OfferedAction {
                    name: action.name().to_string(),
                    allows: mode == corvid_ast::AssistantMode::Allow,
                    requirement: policy.map(PolicyEntry::as_requirement).unwrap_or_default(),
                })
            })
            .collect()
    }
}
