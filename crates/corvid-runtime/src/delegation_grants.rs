//! The answers to a person's grant routes: `POST /__delegations`,
//! `GET /__delegations` and `DELETE /__delegations/<id>`.
//!
//! A signed-in person grants an assistant the actions they choose, each at
//! `confirm` or `allow`, for at most the source's `delegation: up_to` cap.
//! The answer carries a bearer token, shown once and stored only as a hash.
//!
//! `corvid serve` and a built server's runner each check who is signed in
//! their own way, then answer from here, so a grant is made, listed and
//! revoked by the same rules and in the same words on both.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::activity::WaitingConfirmation;
use crate::auth::{DelegatedAction, DelegationCreate, DelegationMode, DelegationRecord, RouteAuthzOutcome, RoutePolicyRequirement};
use crate::SessionAuthRuntime;

/// Where the grant routes are served.
pub const DELEGATIONS_PATH: &str = "/__delegations";

/// The longest label a grant may carry, in characters.
const LABEL_MAX_CHARS: usize = 80;

/// An action the source offers to assistants, as a grant is checked
/// against it.
pub struct OfferedAction {
    /// The action's name.
    pub name: String,
    /// Whether its `assistants:` line is `allow`; otherwise it is `confirm`.
    pub allows: bool,
    /// Who may call it, from its `requires`.
    pub requirement: RoutePolicyRequirement,
}

/// The person a grant is made, listed or revoked for.
pub struct Granter<'a> {
    pub actor_id: &'a str,
    pub tenant_id: &'a str,
}

/// An answer: its status, and its JSON body, or none for `204`.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub status: u16,
    pub body: Option<Value>,
}

impl Answer {
    fn json(status: u16, body: Value) -> Self {
        Self { status, body: Some(body) }
    }

    fn refused(status: u16, error: &str, detail: &str) -> Self {
        Self::json(status, json!({ "error": error, "detail": detail }))
    }
}

/// What a grant route did that each server traces and reports: the host
/// events, by name, and each store failure. A failure's own words name
/// tables and files, so they are for the server's log and never in the
/// answer.
#[derive(Default)]
pub struct Done {
    pub traces: Vec<(&'static str, Value)>,
    pub store_failures: Vec<crate::errors::RuntimeError>,
}

/// What a person is told when their grants could not be read or changed.
const GRANTS_STORE_FAILED: &str = "the store that keeps grants failed; the server log has the details";

/// The answer to a request whose store failed: `detail` for the caller,
/// and the error for the server's log.
fn store_failed(detail: &str, error: crate::errors::RuntimeError) -> (Answer, Done) {
    (Answer::refused(500, "store_failed", detail), Done { traces: Vec::new(), store_failures: vec![error] })
}

/// The host event a grant is traced under.
pub const DELEGATION_EVENT: &str = "delegation";

/// The host event a waiting confirmation's decision is traced under.
pub const CONFIRMATION_EVENT: &str = "assistant.confirmation";

/// The trace of a waiting confirmation decided `status`.
pub fn confirmation_trace(pending: &WaitingConfirmation, status: &str) -> Value {
    crate::assistant_confirmations::trace(&pending.id, &pending.action, &pending.actor_id, status).1
}

/// `POST /__delegations` with `{"label", "actions": [{"action", "mode"}],
/// "expires_in_secs"}`. Each action must be offered to assistants, at no
/// more than the mode its `assistants:` line declares, and the person must
/// be able to call it now; the lifetime is at most the declared cap.
#[allow(clippy::too_many_arguments)]
pub fn create(
    store: &SessionAuthRuntime,
    role_permissions: &HashMap<String, Vec<String>>,
    offered: &[OfferedAction],
    cap_secs: u64,
    granter: Granter<'_>,
    body: &[u8],
    now_ms: u64,
) -> (Answer, Done) {
    let refused = |status, error, detail: &str| (Answer::refused(status, error, detail), Done::default());
    let (request, repeated) = match corvid_public_json::repeated_keys::read_noting_repeats(body) {
        Ok(read) => read,
        // Where it stops being JSON, in the words an action's body gets.
        Err(_) => {
            let told = corvid_public_json::sent_json::SentJson::read(body).err().map_or_else(|| "the body is not JSON".to_string(), |error| error.to_string());
            return refused(400, "invalid_json", &told);
        }
    };
    // A grant that says two things is not made: what the person read when
    // they agreed may be the other one.
    if let Some(twice) = corvid_public_json::action_input_refusals::keys_given_twice(&repeated, corvid_public_json::refused_input::Sent::Body) {
        return (Answer::json(400, twice.to_json()), Done::default());
    }
    let label = request["label"].as_str().unwrap_or_default().trim().to_string();
    if label.is_empty() || label.chars().count() > LABEL_MAX_CHARS {
        return refused(400, "invalid_label", "`label` names the assistant, in 1 to 80 characters");
    }
    let Some(expires_in) = request["expires_in_secs"].as_u64().filter(|secs| *secs > 0) else {
        return refused(400, "invalid_expiry", "`expires_in_secs` is how long the grant lasts, in seconds");
    };
    if expires_in > cap_secs {
        return refused(400, "expiry_beyond_cap", &format!("a grant may last at most {cap_secs} seconds (`delegation: up_to`)"));
    }
    let Some(asked) = request["actions"].as_array().filter(|a| !a.is_empty()) else {
        return refused(400, "invalid_actions", "`actions` lists at least one action and its mode");
    };
    let roles = store.actor_roles(granter.actor_id).unwrap_or_default();
    let mut actions = Vec::new();
    for entry in asked {
        let name = entry["action"].as_str().unwrap_or_default();
        let Some(mode) = entry["mode"].as_str().and_then(DelegationMode::parse) else {
            return refused(400, "invalid_mode", &format!("`{name}`: `mode` is `confirm` or `allow`"));
        };
        // An action not offered to assistants is unknown, as on `/mcp`.
        let Some(action) = offered.iter().find(|a| a.name == name) else {
            return refused(400, "unknown_action", &format!("`{name}` is not offered to assistants"));
        };
        if mode == DelegationMode::Allow && !action.allows {
            return refused(400, "mode_beyond_source", &format!("`{name}` is offered with `confirm` only, so a grant cannot `allow` it"));
        }
        if !matches!(crate::auth::authorize_route(&roles, role_permissions, &action.requirement), RouteAuthzOutcome::Allowed) {
            return refused(403, "beyond_your_authority", &format!("you may not call `{name}`, so you cannot grant it"));
        }
        actions.push(DelegatedAction { action: name.to_string(), mode });
    }
    if let Some(problem) = crate::auth::named_twice(&actions) {
        return refused(400, "invalid_grant", &problem);
    }
    let token = format!("cdg_{}", crate::sign_in::pkce::random_token());
    let record = match store.create_delegation(DelegationCreate {
        id: format!("grant_{}", crate::sign_in::pkce::random_token()),
        actor_id: granter.actor_id.to_string(),
        tenant_id: granter.tenant_id.to_string(),
        label,
        actions,
        raw_token: token.clone(),
        issued_ms: now_ms,
        expires_ms: now_ms + expires_in * 1000,
        max_lifetime_ms: cap_secs * 1000,
    }) {
        Ok(record) => record,
        // The request was checked above, so what is left is the store's.
        Err(error) => {
            let answer = Answer::refused(400, "invalid_grant", "the grant could not be kept; the server log has the details");
            return (answer, Done { traces: Vec::new(), store_failures: vec![error] });
        }
    };
    let mut answer = describe(&record, now_ms);
    // The token is shown once, here, and never again.
    answer["token"] = json!(token);
    (Answer::json(201, answer), Done { traces: vec![(DELEGATION_EVENT, created_trace(&record))], store_failures: Vec::new() })
}

/// `GET /__delegations`: the person's grants, without their tokens.
pub fn list(store: &SessionAuthRuntime, actor_id: &str, now_ms: u64) -> (Answer, Done) {
    match store.list_delegations(actor_id) {
        Ok(grants) => (Answer::json(200, json!({ "delegations": grants.iter().map(|g| describe(g, now_ms)).collect::<Vec<_>>() })), Done::default()),
        Err(error) => store_failed(GRANTS_STORE_FAILED, error),
    }
}

/// `DELETE /__delegations/<id>`: the person revokes one of their grants.
/// Every call made with it stops at once, nothing the assistant asked for
/// under it stays pending, and someone else's grant is unknown.
pub fn revoke(store: &SessionAuthRuntime, activity: &crate::activity::ActivityStore, id: &str, actor_id: &str, now_ms: u64) -> (Answer, Done) {
    match store.revoke_delegation(id, actor_id, now_ms) {
        Ok(true) => {
            let mut done = Done { traces: vec![(DELEGATION_EVENT, json!({ "status": "revoked", "delegation": id, "actor": actor_id }))], store_failures: Vec::new() };
            match activity.end_confirmations_under(id) {
                Ok(ended) => {
                    for pending in ended {
                        done.traces.push((CONFIRMATION_EVENT, confirmation_trace(&pending, "revoked")));
                        if let Some(entry) = pending.activity.as_deref() {
                            if let Err(error) = activity.decide_confirmation(entry, &pending.actor_id, "revoked", now_ms) {
                                done.store_failures.push(error);
                            }
                        }
                    }
                    (Answer { status: 204, body: None }, done)
                }
                Err(error) => {
                    done.store_failures.push(error);
                    let detail = "the grant is revoked, but the calls waiting under it could not be ended; the server log has the details";
                    (Answer::refused(500, "store_failed", detail), done)
                }
            }
        }
        Ok(false) => (Answer::refused(404, "unknown_delegation", ""), Done::default()),
        Err(error) => store_failed(GRANTS_STORE_FAILED, error),
    }
}

/// A grant as its routes show it: never its token.
pub fn describe(grant: &DelegationRecord, now_ms: u64) -> Value {
    let status = if grant.revoked_ms.is_some() {
        "revoked"
    } else if grant.is_live(now_ms) {
        "live"
    } else {
        "expired"
    };
    json!({
        "id": grant.id,
        "label": grant.label,
        "actions": described_actions(grant),
        "issued_ms": grant.issued_ms,
        "expires_ms": grant.expires_ms,
        "status": status,
    })
}

fn described_actions(grant: &DelegationRecord) -> Vec<Value> {
    grant.actions.iter().map(|a| json!({ "action": a.action, "mode": a.mode.as_str() })).collect()
}

fn created_trace(grant: &DelegationRecord) -> Value {
    json!({
        "status": "created",
        "delegation": grant.id,
        "label": grant.label,
        "actor": grant.actor_id,
        "actions": described_actions(grant),
        "expires_ms": grant.expires_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{ActivityRequest, ActivityStore, Confirmation, Execution, RequestedBy};
    use crate::auth::AuthActor;

    fn store_with(actor: &str) -> SessionAuthRuntime {
        let auth = SessionAuthRuntime::open_in_memory().unwrap();
        auth.upsert_actor(AuthActor {
            id: actor.into(),
            tenant_id: "public".into(),
            display_name: actor.into(),
            actor_kind: "user".into(),
            auth_method: "oauth".into(),
            assurance_level: "aal1".into(),
            role_fingerprint: String::new(),
            permission_fingerprint: String::new(),
            created_ms: 0,
            updated_ms: 0,
        })
        .unwrap();
        auth
    }

    fn offered() -> Vec<OfferedAction> {
        vec![OfferedAction { name: "move_card".into(), allows: false, requirement: RoutePolicyRequirement::default() }]
    }

    /// An action named twice is the person's to correct, and is said before
    /// the store is asked.
    #[test]
    fn a_grant_that_names_an_action_twice_is_told_so() {
        let auth = store_with("ana");
        let twice = json!([{ "action": "move_card", "mode": "confirm" }, { "action": "move_card", "mode": "confirm" }]);
        let body = json!({ "label": "Desk assistant", "actions": twice, "expires_in_secs": 60 }).to_string();
        let (answer, done) = create(&auth, &HashMap::new(), &offered(), 3600, Granter { actor_id: "ana", tenant_id: "public" }, body.as_bytes(), 1_000);
        assert_eq!(answer, Answer::refused(400, "invalid_grant", "action `move_card` is named twice in one delegation"));
        assert!(done.store_failures.is_empty());
    }

    /// A body that is not JSON is told where it stops being JSON, as an
    /// action's is.
    #[test]
    fn a_grant_that_is_not_json_is_told_where() {
        let auth = store_with("ana");
        let granter = Granter { actor_id: "ana", tenant_id: "public" };
        let (answer, _) = create(&auth, &HashMap::new(), &offered(), 3600, granter, br#"{"label": "Desk" "actions": []}"#, 1_000);
        let body = answer.body.unwrap();
        let told = body["detail"].as_str().unwrap_or_default().to_string();
        assert_eq!((answer.status, &body["error"]), (400, &json!("invalid_json")));
        assert!(told.starts_with("The body is not JSON: ") && told.contains("line 1"), "{told}");
    }

    /// Revoking a grant ends what its assistant asked for and still waits:
    /// each is recorded as revoked, refused, and traced, on both servers.
    #[test]
    fn revoking_a_grant_ends_what_waits_under_it() {
        let auth = store_with("ana");
        let activity = ActivityStore::in_memory().unwrap();
        let granter = Granter { actor_id: "ana", tenant_id: "public" };
        let body = json!({ "label": "Desk assistant", "actions": [{ "action": "move_card", "mode": "confirm" }], "expires_in_secs": 60 }).to_string();
        let (made, done) = create(&auth, &HashMap::new(), &offered(), 3600, granter, body.as_bytes(), 1_000);
        assert_eq!(made.status, 201, "{made:?}");
        assert_eq!(done.traces[0].0, DELEGATION_EVENT);
        let id = made.body.as_ref().unwrap()["id"].as_str().unwrap().to_string();

        let entry = activity
            .record(&ActivityRequest {
                tenant_id: "public".into(),
                actor_id: "ana".into(),
                action: "move_card".into(),
                requested_by: RequestedBy::Assistant { delegation: Some(id.clone()), label: Some("Desk assistant".into()) },
                inputs: json!({ "card": 7 }),
                requested_ms: 1_100,
            })
            .unwrap();
        activity
            .hold_confirmation(&WaitingConfirmation {
                id: "c1".into(),
                action: "move_card".into(),
                tenant_id: "public".into(),
                actor_id: "ana".into(),
                inputs: json!({ "card": 7 }),
                expires_ms: 9_000,
                activity: Some(entry.clone()),
                delegation: Some(id.clone()),
            })
            .unwrap();

        let (revoked, done) = revoke(&auth, &activity, &id, "ana", 2_000);
        assert_eq!(revoked, Answer { status: 204, body: None });
        assert!(done.store_failures.is_empty());
        assert_eq!(
            done.traces,
            vec![
                (DELEGATION_EVENT, json!({ "status": "revoked", "delegation": id, "actor": "ana" })),
                (CONFIRMATION_EVENT, json!({ "confirmation": "c1", "action": "move_card", "actor": "ana", "status": "revoked" })),
            ]
        );
        assert_eq!(activity.waiting_confirmation("c1").unwrap(), None, "nothing stays pending under a revoked grant");
        let recorded = activity.get(&entry, "public", "ana").unwrap().unwrap();
        assert_eq!(recorded.confirmation, Some(Confirmation { status: "revoked".into(), by: Some("ana".into()), at_ms: Some(2_000), id: None, expires_ms: None }));
        assert_eq!(recorded.execution, Execution::Refused { at_ms: 2_000, reason: "the request was revoked".into() });

        // Someone else's grant, or one already revoked, is unknown.
        assert_eq!(revoke(&auth, &activity, &id, "ana", 3_000).0.status, 404);
        assert_eq!(revoke(&auth, &activity, &id, "bo", 3_000).0.status, 404);
    }

    /// A grant lists without its token, and says when it has ended.
    #[test]
    fn a_grant_is_listed_without_its_token() {
        let auth = store_with("ana");
        let body = json!({ "label": "Desk assistant", "actions": [{ "action": "move_card", "mode": "confirm" }], "expires_in_secs": 60 }).to_string();
        let (made, _) = create(&auth, &HashMap::new(), &offered(), 3600, Granter { actor_id: "ana", tenant_id: "public" }, body.as_bytes(), 1_000);
        assert!(made.body.as_ref().unwrap()["token"].as_str().unwrap().starts_with("cdg_"));
        let live = list(&auth, "ana", 2_000).0.body.unwrap();
        assert_eq!(live["delegations"][0]["status"], "live");
        assert!(live["delegations"][0].get("token").is_none(), "the token is shown once, when made");
        assert_eq!(list(&auth, "ana", 1_000 + 61_000).0.body.unwrap()["delegations"][0]["status"], "expired");
    }
}
