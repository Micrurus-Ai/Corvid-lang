//! Who may read or cancel a run, asked of a route runner.
//!
//! A built server keeps the runs it gave receipts for, but holds no policy
//! of its own: the program, with its policy, lives in the runner. So before
//! it answers `GET /runs/<run>` (or cancels a run), it starts the runner on
//! the run's action with [`RUN_CHECK_ENV`] set and the reader's credentials
//! on standard input. The runner checks them as `corvid serve` checks a
//! reader (`serve_cmd/action_runs.rs::caller_is_starter`): through an
//! assistant's grant that covers the action, or the action's own policy for
//! the session. It prints who the caller is, and the server compares that
//! with who started the run. A refusal is answered as any refusal is, and
//! the server passes it on, as `corvid serve` passes on a policy's refusal (`docs/proposals/run-receipts-on-a-built-server.md`).
//! A check is not a run and leaves no trace.

use serde_json::{json, Value};

use super::action_endpoint_exports::{ActionCall, ActionEntry};
use super::route_runner_exports::{answer_policy_refusal, authorization_trace, authorize_or_refuse, now_ms, print_answer, session_store, PolicyEntry, RouteTable};
use crate::route_policy::PolicyRefusal;

/// Set by the server to `read` or `cancel` when it asks whether the caller
/// may read or cancel a run of the route's action, or to `serve` when it
/// keeps one runner to answer every such check (see [`serve_when_asked`]).
pub const RUN_CHECK_ENV: &str = "CORVID_RUN_CHECK";

/// When the server asks, check the caller of `call` against the action
/// served at `label` (`POST /actions/<name>`) with `policy`, print `{"actor": .., "tenant": ..}`, and end the process;
/// otherwise return.
pub(super) fn answer_when_asked(table: &RouteTable, label: &str, policy: Option<&PolicyEntry>, entry: &ActionEntry, call: &ActionCall) {
    let Some(method) = std::env::var(RUN_CHECK_ENV).ok().as_deref().and_then(method_of) else {
        return;
    };
    super::state::not_a_run();
    match caller(table, label, policy, entry, call, method) {
        Ok(caller) => print_answer(&caller.to_string()),
        Err(refusal) => answer_policy_refusal(refusal),
    }
    super::process_end::end_process(0)
}

/// When the server keeps one runner for every check, answer them in turn
/// until the server closes the runner's input, and end the process;
/// otherwise return.
///
/// Each check is one line, `{"route": <index>, "check": "read" | "cancel",
/// "call": <the call's head>}`, and each answer one line: the caller,
/// `{"actor": .., "tenant": ..}`, or the policy's refusal,
/// `{"refused": <status>, "body": <its answer>}`. The check is the one
/// [`answer_when_asked`] makes; a runner started for one check costs a
/// process per read, and an open progress stream re-checks every second.
pub(super) fn serve_when_asked(table: &RouteTable) {
    if std::env::var(RUN_CHECK_ENV).ok().as_deref() != Some("serve") {
        return;
    }
    super::state::not_a_run_from_now();
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let answer = answer_one(table, &line).unwrap_or_else(|problem| json!({ "error": problem }));
        if writeln!(stdout, "{answer}").and_then(|()| stdout.flush()).is_err() {
            break;
        }
    }
    super::process_end::end_process(0)
}

fn answer_one(table: &RouteTable, line: &str) -> Result<Value, String> {
    let asked: Value = serde_json::from_str(line).map_err(|error| format!("a check does not read: {error}"))?;
    let route = asked["route"].as_u64().and_then(|route| usize::try_from(route).ok()).ok_or("a check names no route")?;
    let method = asked["check"].as_str().and_then(method_of).ok_or("a check is neither read nor cancel")?;
    let (label, policy, entry) = table.action_route_at(route).ok_or("a check names a route that serves no action")?;
    let call = super::action_endpoint_exports::call_without_body(&asked["call"].to_string())?;
    Ok(match caller(table, label, policy, entry, &call, method) {
        Ok(caller) => caller,
        // The status a one-check runner's exit gives the server: 401, or
        // 403 for every other refusal (`answer_policy_refusal`).
        Err(refusal) => json!({ "refused": if refusal.status == 401 { 401 } else { 403 }, "body": refusal.public_json().to_string() }),
    })
}

/// The request method a check is made as: a read is a GET, a cancel a POST.
fn method_of(check: &str) -> Option<&'static str> {
    match check {
        "read" => Some("GET"),
        "cancel" => Some("POST"),
        _ => None,
    }
}

/// Who the caller of `call` is, checked against the action served at
/// `label` with `policy` as a request of `method`, or the policy's
/// refusal. A caller who may not read the action's runs is no one.
fn caller(table: &RouteTable, label: &str, policy: Option<&PolicyEntry>, entry: &ActionEntry, call: &ActionCall, method: &str) -> Result<Value, PolicyRefusal> {
    let route_path = label.split_once(' ').map_or(label, |(_, path)| path);
    let caller = match call.bearer() {
        // An assistant reads a run through a grant that covers the action
        // at any mode, as under `corvid serve`.
        Some(token) => {
            let identity = table.identity.as_ref().ok_or(PolicyRefusal::UNAUTHENTICATED)?;
            let policy = policy
                .map(PolicyEntry::as_ir)
                .unwrap_or(corvid_ir::IrRoutePolicy { authenticated: false, roles: Vec::new(), permissions: Vec::new() });
            let (caller, grant) = crate::route_policy::enforce_grant(&session_store(), &identity.role_permissions, &policy, route_path, token, authorization_trace, now_ms())?;
            // A grant that does not cover the action reads no run of it,
            // which is answered as no such run, never as a refusal.
            if grant.mode_for(entry.name()).is_none() {
                return Ok(json!({ "actor": null, "tenant": null }));
            }
            caller
        }
        // A person reads through their session, checked by the action's
        // policy for this method: a cancel is a POST and carries its CSRF
        // token, as every session POST does. An action that lets anyone in
        // gives no receipts, so it has no run anyone may read.
        None => match policy.filter(|policy| policy.as_ir().requires_auth()) {
            Some(policy) => authorize_or_refuse(table, policy, &format!("{method} {route_path}"), call.credentials())?,
            None => return Err(PolicyRefusal::INSUFFICIENT_AUTHORITY),
        },
    };
    Ok(json!({ "actor": caller.actor.id, "tenant": caller.actor.tenant_id }))
}
