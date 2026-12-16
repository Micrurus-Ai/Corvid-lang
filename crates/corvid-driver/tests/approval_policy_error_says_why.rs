//! An approval policy that cannot work is one error whose first line
//! gives the reason, with help that is the fix for that reason. It used
//! to be "invalid approval policy on route `/refund`", printed twice for
//! one cause, with the reason only under the underline and a help that
//! said to add a policy already written.

use corvid_driver::compile_to_ir;

/// A help desk whose refund waits for a manager. `roles` is the lines
/// under `roles:`, and `policy` the line before the route.
fn desk(roles: &str, policy: &str, body: &str) -> String {
    format!(
        "
agent close(id: Int) -> String:
{body}

type Ask:
    id: Int

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"main\")
    roles:
{roles}

traces: none

server desk:
{policy}    route POST \"/refund\" body Ask -> json String requires authenticated:
        return close(body.id)
"
    )
}

const APPROVES: &str = "    approve Close(id)
    return \"closed\"";
const POLICY: &str = "    @approval(role: \"manager\", risk: \"refund\", data: \"ticket\", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
";

/// The E0108 errors of a program, each as (message, help).
fn policy_errors(source: &str) -> Vec<(String, String)> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(errors) => {
            let others: Vec<_> = errors.iter().filter(|error| error.code != "E0108").map(|error| format!("[{}] {}", error.code, error.message)).collect();
            assert!(others.is_empty(), "only the approval policy is wrong here: {others:#?}");
            errors.into_iter().map(|error| (error.message, error.hint.unwrap_or_default())).collect()
        }
    }
}

#[test]
fn a_role_that_is_not_declared_is_one_error_that_says_so() {
    let found = policy_errors(&desk("        helper: \"tickets.use\"", POLICY, APPROVES));
    assert_eq!(found.len(), 1, "{found:#?}");
    let (message, help) = &found[0];
    assert_eq!(message, "the approval policy on route `/refund` names the reviewer role `manager`, and role `manager` is not declared in the identity block");
    assert!(help.contains("write `manager: \"approvals.decide\"`"), "{help}");
    // The reason is in the first line of the report: nothing before it ends at a colon.
    assert!(!message.contains(':'), "{message}");

    // Doing what the help says makes the program compile.
    let fixed = desk("        helper: \"tickets.use\"
        manager: \"approvals.decide\"", POLICY, APPROVES);
    assert!(policy_errors(&fixed).is_empty());
}

#[test]
fn a_role_that_cannot_decide_is_one_error_that_says_so() {
    let found = policy_errors(&desk("        manager: \"tickets.use\"", POLICY, APPROVES));
    assert_eq!(found.len(), 1, "{found:#?}");
    let (message, help) = &found[0];
    assert_eq!(message, "the approval policy on route `/refund` names the reviewer role `manager`, and role `manager` does not grant `approvals.decide`, so the approval could never be decided");
    assert!(help.contains("add `approvals.decide` to the permissions of role `manager`"), "{help}");

    // Doing what the help says makes the program compile.
    assert!(policy_errors(&desk("        manager: \"tickets.use, approvals.decide\"", POLICY, APPROVES)).is_empty());
}

/// It is the named role that must be able to decide. That another role
/// can was once enough: a policy naming `manager` compiled, requests were
/// queued, and every manager who tried to approve was refused for lacking
/// the permission. An AI tester building its own application met it
/// (2026-12-16).
#[test]
fn another_role_that_can_decide_does_not_make_the_named_one_able_to() {
    let roles = "        manager: \"tickets.use\"
        auditor: \"approvals.decide\"";
    let found = policy_errors(&desk(roles, POLICY, APPROVES));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].0.contains("role `manager` does not grant `approvals.decide`"), "{}", found[0].0);
}

#[test]
fn a_missing_policy_and_a_policy_with_no_approve_each_say_what_to_do() {
    let roles = "        manager: \"approvals.decide\"";
    let missing = policy_errors(&desk(roles, "", APPROVES));
    assert_eq!(missing.len(), 1, "{missing:#?}");
    assert!(missing[0].0.starts_with("route `/refund` can reach an `approve`, so it must declare a complete `@approval(...)` policy"), "{}", missing[0].0);
    assert!(missing[0].1.starts_with("add a complete `@approval(role:"), "{}", missing[0].1);

    let unused = policy_errors(&desk(roles, POLICY, "    return \"closed\""));
    assert_eq!(unused.len(), 1, "{unused:#?}");
    assert_eq!(unused[0].0, "the `@approval(...)` on route `/refund` is only valid when it can reach an `approve` boundary, and nothing it runs does");
    assert_eq!(unused[0].1, "remove the `@approval(...)`, or add the `approve` statement it is for");
}
