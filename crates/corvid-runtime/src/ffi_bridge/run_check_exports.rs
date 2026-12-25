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

use serde_json::json;

use super::action_endpoint_exports::{ActionCall, ActionEntry};
use super::route_runner_exports::{answer_policy_refusal, authorization_trace, authorize, now_ms, print_answer, session_store, PolicyEntry, RouteTable};

/// Set by the server to `read` or `cancel` when it asks whether the caller
/// may read or cancel a run of the route's action.
pub const RUN_CHECK_ENV: &str = "CORVID_RUN_CHECK";

/// When the server asks, check the caller of `call` against the action
/// served at `label` (`POST /actions/<name>`) with `policy`, print `{"actor": .., "tenant": ..}`, and end the process;
/// otherwise return.
pub(super) fn answer_when_asked(table: &RouteTable, label: &str, policy: Option<&PolicyEntry>, entry: &ActionEntry, call: &ActionCall) {
    let method = match std::env::var(RUN_CHECK_ENV).ok().as_deref() {
        Some("read") => "GET",
        Some("cancel") => "POST",
        _ => return,
    };
    super::state::not_a_run();
    let route_path = label.split_once(' ').map_or(label, |(_, path)| path);
    let caller = match call.bearer() {
        // An assistant reads a run through a grant that covers the action
        // at any mode, as under `corvid serve`.
        Some(token) => {
            let Some(identity) = &table.identity else { answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED) };
            let policy = policy
                .map(PolicyEntry::as_ir)
                .unwrap_or(corvid_ir::IrRoutePolicy { authenticated: false, roles: Vec::new(), permissions: Vec::new() });
            let (caller, grant) = crate::route_policy::enforce_grant(&session_store(), &identity.role_permissions, &policy, route_path, token, authorization_trace, now_ms())
                .unwrap_or_else(|refusal| answer_policy_refusal(refusal));
            // A grant that does not cover the action reads no run of it,
            // which is answered as no such run, never as a refusal.
            if grant.mode_for(entry.name()).is_none() {
                print_answer(&json!({ "actor": null, "tenant": null }).to_string());
                super::process_end::end_process(0)
            }
            caller
        }
        // A person reads through their session, checked by the action's
        // policy for this method: a cancel is a POST and carries its CSRF
        // token, as every session POST does. An action that lets anyone in
        // gives no receipts, so it has no run anyone may read.
        None => match policy.filter(|policy| policy.as_ir().requires_auth()) {
            Some(policy) => authorize(table, policy, &format!("{method} {route_path}"), call.credentials()),
            None => answer_policy_refusal(crate::route_policy::PolicyRefusal::INSUFFICIENT_AUTHORITY),
        },
    };
    print_answer(&json!({ "actor": caller.actor.id, "tenant": caller.actor.tenant_id }).to_string());
    super::process_end::end_process(0)
}
