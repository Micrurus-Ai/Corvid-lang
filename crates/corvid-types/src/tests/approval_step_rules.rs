//! Who may approve the steps of one request: `reviewers:` on `@approval`,
//! required where an entry point can reach more than one `approve`
//! (warning W0102 first), and `by "role"` on an `approve`, checked as the
//! policy's role is
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).

use super::*;

fn program(policy_extra: &str, body: &str) -> String {
    format!(
        r#"
identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        clerk: "payments.ask"
        manager: "approvals.decide"
        finance: "approvals.decide"

agent pay(id: Int) -> String:
{body}
    return "paid"

traces: none

server accounts:
    @approval(role: "manager", risk: "payment", data: "supplier", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true{policy_extra})
    route POST "/pay" body Int -> json String requires authenticated:
        return pay(body)
"#
    )
}

fn reviewer_warnings(checked: &Checked) -> Vec<String> {
    checked
        .warnings
        .iter()
        .filter(|warning| warning.kind.code() == "W0102")
        .map(|warning| warning.kind.message())
        .collect()
}

#[test]
fn two_steps_without_a_reviewer_rule_are_warned_by_name() {
    let checked = check(&program("", "    approve ManagerSignOff(id)\n    approve FinanceSignOff(id) by \"finance\""));
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
    let warned = reviewer_warnings(&checked);
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("route `/pay`") && warned[0].contains("ManagerSignOff, FinanceSignOff"), "{warned:?}");
    let warning = checked.warnings.iter().find(|warning| warning.kind.code() == "W0102").unwrap();
    assert!(warning.kind.stops_compiling(), "it will stop compiling, so `corvid upgrade check` lists it");
    assert!(warning.kind.hint().is_some_and(|hint| hint.contains("reviewers: different") && hint.contains("reviewers: may_repeat")));
}

#[test]
fn a_declared_rule_or_a_single_step_needs_no_warning() {
    for extra in [", reviewers: different", ", reviewers: may_repeat"] {
        let checked = check(&program(extra, "    approve ManagerSignOff(id)\n    approve FinanceSignOff(id)"));
        assert!(checked.errors.is_empty() && reviewer_warnings(&checked).is_empty(), "{extra}: {:?} {:?}", checked.errors, checked.warnings);
    }
    let one = check(&program("", "    approve ManagerSignOff(id)"));
    assert!(one.errors.is_empty() && reviewer_warnings(&one).is_empty(), "{:?}", one.warnings);
}

#[test]
fn an_approve_in_a_loop_or_a_called_agent_counts_as_more_than_one() {
    let in_loop = check(&program("", "    for n in [1, 2]:\n        approve PayOne(n)"));
    assert_eq!(reviewer_warnings(&in_loop).len(), 1, "{:?}", in_loop.warnings);

    // One `approve` here and one in an agent it calls.
    let src = program("", "    approve ManagerSignOff(id)\n    checked = check_twice(id)").replace(
        "agent pay(id: Int)",
        "agent check_twice(id: Int) -> String:\n    approve FinanceSignOff(id)\n    return \"checked\"\n\nagent pay(id: Int)",
    );
    let called = check(&src);
    assert!(called.errors.is_empty(), "{:?}", called.errors);
    assert_eq!(reviewer_warnings(&called).len(), 1, "{:?}", called.warnings);
}

#[test]
fn a_role_named_with_by_must_be_declared_and_able_to_decide() {
    let undeclared = check(&program(", reviewers: different", "    approve ManagerSignOff(id)\n    approve FinanceSignOff(id) by \"treasury\""));
    assert!(
        undeclared.errors.iter().any(|error| matches!(&error.kind, TypeErrorKind::ApprovalPolicyInvalid { message, .. } if message.contains("names the reviewer role `treasury`") && message.contains("not declared"))),
        "{:?}",
        undeclared.errors
    );
    let cannot_decide = check(&program(", reviewers: different", "    approve ManagerSignOff(id)\n    approve FinanceSignOff(id) by \"clerk\""));
    assert!(
        cannot_decide.errors.iter().any(|error| matches!(&error.kind, TypeErrorKind::ApprovalPolicyInvalid { message, .. } if message.contains("role `clerk` does not grant `approvals.decide`"))),
        "{:?}",
        cannot_decide.errors
    );
}
