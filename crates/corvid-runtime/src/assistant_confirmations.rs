//! A call an assistant asked for, held until the person it acts for
//! decides it.
//!
//! An action offered with `assistants: confirm`, or named at `confirm` by a
//! grant, does not run when an assistant calls it: the call is recorded in
//! the person's history as waiting, kept in the activity store, and run
//! only when that same person confirms it at
//! `POST /__confirmations/<id>/confirm`. `/decline` drops it.
//!
//! `corvid serve` and a built server's runner hold and decide calls here,
//! over the one activity store; each runs a confirmed call its own way
//! (`docs/proposals/built-servers-serve-assistants.md`).

use serde_json::{json, Value};

use crate::activity::{ActivityRequest, ActivityStore, Confirmation, Execution, RequestedBy, WaitingConfirmation};
use crate::assistant_answers::{self, CONFIRMATION_WINDOW_MS};
use crate::delegation_grants::{Answer, Done, CONFIRMATION_EVENT};
use crate::SessionAuthRuntime;

/// The trace of a held call at one step: `proposed`, `confirmed`,
/// `declined`, `expired` or `revoked`.
pub fn trace(confirmation: &str, action: &str, actor: &str, status: &str) -> (&'static str, Value) {
    (CONFIRMATION_EVENT, json!({ "confirmation": confirmation, "action": action, "actor": actor, "status": status }))
}

/// A call an assistant asked for, to hold.
pub struct Asked<'a> {
    /// The held call's id, which its confirm and decline paths name.
    pub id: String,
    pub action: &'a str,
    pub tenant_id: &'a str,
    pub actor_id: &'a str,
    /// The inputs as the person's history shows them: one field per input
    /// parameter, in public JSON.
    pub shown_inputs: Value,
    /// The inputs as the action's own input decoder reads them back.
    pub kept_inputs: Value,
    /// The grant the assistant asked under, and its label.
    pub grant: Option<(&'a str, &'a str)>,
    pub now_ms: u64,
}

/// Hold the call for its person, and answer the assistant. The call is the
/// person's history from now: who asked, and that it waits for them. A
/// history that could not be written is reported, never a reason to
/// refuse; a call that could not be kept is.
pub fn hold(activity: &ActivityStore, asked: Asked<'_>) -> (Value, Done) {
    hold_saying(activity, asked, None)
}

/// [`hold`], with what the assistant said about its call
/// (`assistant_answers::assistant_said`) kept on the person's entry and in
/// the `proposed` trace, as the assistant's words: data, never a reason
/// anything is decided by.
pub fn hold_saying(activity: &ActivityStore, asked: Asked<'_>, said: Option<&str>) -> (Value, Done) {
    let mut done = Done::default();
    let requested_by = RequestedBy::Assistant {
        delegation: asked.grant.map(|(id, _)| id.to_string()),
        label: asked.grant.map(|(_, label)| label.to_string()),
    };
    let entry = match activity.record(&ActivityRequest {
        tenant_id: asked.tenant_id.to_string(),
        actor_id: asked.actor_id.to_string(),
        action: asked.action.to_string(),
        requested_by,
        inputs: asked.shown_inputs,
        requested_ms: asked.now_ms,
    }) {
        Ok(entry) => Some(entry),
        Err(error) => {
            done.store_failures.push(error);
            None
        }
    };
    let expires_ms = asked.now_ms + CONFIRMATION_WINDOW_MS;
    if let Some(entry) = &entry {
        // The person's page decides it from their history, so the entry
        // names the request while it waits.
        let pending = Confirmation { status: "pending".into(), by: None, at_ms: None, id: Some(asked.id.clone()), expires_ms: Some(expires_ms) };
        if let Err(error) = activity.set_confirmation(entry, &pending) {
            done.store_failures.push(error);
        }
        if let Some(said) = said {
            if let Err(error) = activity.set_assistant_said(entry, said) {
                done.store_failures.push(error);
            }
        }
    }
    let waiting = WaitingConfirmation {
        id: asked.id.clone(),
        action: asked.action.to_string(),
        tenant_id: asked.tenant_id.to_string(),
        actor_id: asked.actor_id.to_string(),
        inputs: asked.kept_inputs,
        expires_ms,
        activity: entry,
        delegation: asked.grant.map(|(id, _)| id.to_string()),
    };
    if let Err(error) = activity.hold_confirmation(&waiting) {
        done.store_failures.push(error);
        return (assistant_answers::not_held(), done);
    }
    let (event, mut proposed) = trace(&asked.id, asked.action, asked.actor_id, "proposed");
    if let Some(said) = said {
        proposed["assistant_said"] = json!(said);
    }
    done.traces.push((event, proposed));
    (assistant_answers::held_for_confirmation(asked.action, &asked.id), done)
}

/// What a person's decision on a held call comes to.
pub enum Decided {
    /// Answered here: the call is unknown, not theirs, past its time,
    /// under a grant no longer live, or declined.
    Answered(Answer),
    /// Confirmed: the server runs it, checking the action's `requires`
    /// fresh, and records why if it does not run.
    Run(WaitingConfirmation),
}

/// The person `actor_id` in `tenant_id` decides held call `id`. Only that
/// person may; a decision ends the call once, so of two at the same moment
/// one goes on.
pub fn decide(activity: &ActivityStore, auth: &SessionAuthRuntime, id: &str, actor_id: &str, tenant_id: &str, confirm: bool, now_ms: u64) -> (Decided, Done) {
    let mut done = Done::default();
    let unknown = || Decided::Answered(Answer { status: 404, body: Some(json!({ "error": "unknown_confirmation" })) });
    let pending = match activity.waiting_confirmation(id) {
        Ok(Some(waiting)) => waiting,
        Ok(None) => return (unknown(), done),
        Err(error) => {
            done.store_failures.push(error);
            return (unknown(), done);
        }
    };
    if pending.actor_id != actor_id || pending.tenant_id != tenant_id {
        return (Decided::Answered(Answer { status: 403, body: Some(json!({ "error": "only the person the assistant acts for may decide" })) }), done);
    }
    if !matches!(activity.end_confirmation(id), Ok(true)) {
        return (unknown(), done);
    }
    let ended = |status: &str, answer: Answer, done: &mut Done| {
        done.traces.push(trace(id, &pending.action, &pending.actor_id, status));
        if let Some(entry) = pending.activity.as_deref() {
            if let Err(error) = activity.decide_confirmation(entry, &pending.actor_id, status, now_ms) {
                done.store_failures.push(error);
            }
        }
        Decided::Answered(answer)
    };
    if pending.expires_ms <= now_ms {
        let answer = ended("expired", Answer { status: 410, body: Some(json!({ "error": "confirmation_expired" })) }, &mut done);
        return (answer, done);
    }
    // A call asked under a grant that has since ended is not the person's
    // to confirm any more. (Revoking a grant ends its calls at once,
    // `delegation_grants::revoke`.)
    if let Some(grant) = &pending.delegation {
        let live = auth.get_delegation(grant).ok().flatten().is_some_and(|grant| grant.is_live(now_ms));
        if !live {
            let answer = ended("revoked", Answer { status: 410, body: Some(json!({ "error": "grant_revoked" })) }, &mut done);
            return (answer, done);
        }
    }
    if !confirm {
        let answer = ended("declined", Answer { status: 200, body: Some(json!({ "status": "declined" })) }, &mut done);
        return (answer, done);
    }
    // The person decided, and the call is spent: whatever stops it from
    // here is its result, never a call still waiting for them.
    if let Some(entry) = pending.activity.as_deref() {
        if let Err(error) = activity.decide_confirmation(entry, &pending.actor_id, "confirmed", now_ms) {
            done.store_failures.push(error);
        }
    }
    (Decided::Run(pending), done)
}

/// A confirmed call that did not run, on its history `entry`, with why.
pub fn did_not_run(activity: &ActivityStore, entry: Option<&str>, reason: &str, now_ms: u64) -> Option<crate::errors::RuntimeError> {
    let entry = entry?;
    activity.set_execution(entry, &Execution::Refused { at_ms: now_ms, reason: reason.into() }).err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{AuthActor, DelegatedAction, DelegationCreate, DelegationMode};

    fn auth() -> SessionAuthRuntime {
        let auth = SessionAuthRuntime::open_in_memory().unwrap();
        auth.upsert_actor(AuthActor {
            id: "ana".into(),
            tenant_id: "public".into(),
            display_name: "ana".into(),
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

    fn ask(activity: &ActivityStore, id: &str, grant: Option<(&str, &str)>) -> Value {
        hold(
            activity,
            Asked {
                id: id.into(),
                action: "tag_card",
                tenant_id: "public",
                actor_id: "ana",
                shown_inputs: json!({ "card": 7 }),
                kept_inputs: json!({ "card": 7 }),
                grant,
                now_ms: 1_000,
            },
        )
        .0
    }

    fn status(decided: &Decided) -> u16 {
        match decided {
            Decided::Answered(answer) => answer.status,
            Decided::Run(_) => 0,
        }
    }

    /// A held call is the person's to decide, once, within its window.
    #[test]
    fn a_held_call_is_decided_once_by_its_person() {
        let (activity, auth) = (ActivityStore::in_memory().unwrap(), auth());
        assert_eq!(ask(&activity, "c1", None)["structuredContent"]["status"], "confirmation_required");
        let entry = activity.list("public", "ana", 10, None).unwrap()[0].clone();
        assert_eq!(entry.confirmation.as_ref().unwrap().status, "pending");

        assert_eq!(status(&decide(&activity, &auth, "c1", "bo", "public", true, 2_000).0), 403, "someone else leaves it waiting");
        let (decided, done) = decide(&activity, &auth, "c1", "ana", "public", true, 2_000);
        assert!(matches!(&decided, Decided::Run(pending) if pending.inputs == json!({ "card": 7 })));
        assert!(done.store_failures.is_empty());
        assert_eq!(activity.list("public", "ana", 10, None).unwrap()[0].confirmation.as_ref().unwrap().status, "confirmed");
        assert_eq!(status(&decide(&activity, &auth, "c1", "ana", "public", true, 2_000).0), 404, "decided once");
    }

    #[test]
    fn a_held_call_is_declined_or_expires() {
        let (activity, auth) = (ActivityStore::in_memory().unwrap(), auth());
        ask(&activity, "c1", None);
        ask(&activity, "c2", None);
        let (declined, done) = decide(&activity, &auth, "c1", "ana", "public", false, 2_000);
        assert_eq!(status(&declined), 200);
        assert_eq!(done.traces[0].1["status"], "declined");
        let late = 1_000 + CONFIRMATION_WINDOW_MS;
        let (expired, _) = decide(&activity, &auth, "c2", "ana", "public", true, late);
        assert_eq!(status(&expired), 410);
        for entry in activity.list("public", "ana", 10, None).unwrap() {
            assert!(matches!(entry.execution, Execution::Refused { .. }), "a call that will not run is ended: {entry:?}");
        }
    }

    /// A call asked under a grant that has ended is refused when decided.
    #[test]
    fn a_held_call_under_an_ended_grant_is_refused() {
        let (activity, auth) = (ActivityStore::in_memory().unwrap(), auth());
        auth.create_delegation(DelegationCreate {
            id: "g1".into(),
            actor_id: "ana".into(),
            tenant_id: "public".into(),
            label: "Desk assistant".into(),
            actions: vec![DelegatedAction { action: "tag_card".into(), mode: DelegationMode::Confirm }],
            raw_token: "cdg_test".into(),
            issued_ms: 0,
            expires_ms: 1_500,
            max_lifetime_ms: 10_000,
        })
        .unwrap();
        ask(&activity, "c1", Some(("g1", "Desk assistant")));
        let (decided, _) = decide(&activity, &auth, "c1", "ana", "public", true, 2_000);
        assert!(matches!(decided, Decided::Answered(Answer { status: 410, body: Some(ref body) }) if body["error"] == "grant_revoked"));
    }
}
