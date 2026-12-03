use std::fs;
use std::path::Path;

use corvid_native_runtime::corvid_runtime::approver_bridge::{
    clear_registered_approver, evaluate_registered_approver, register_approver_from_source,
    simulate_approver_source, ApprovalSiteInput, CorvidApproverLoadStatus,
};
use serde_json::json;

/// Each test writes its approver first, so installing the interpreter here
/// installs it for every test, as a library's loading entry point does.
fn write_source(dir: &Path, name: &str, source: &str) -> std::path::PathBuf {
    corvid_vm::approver_engine::install();
    let path = dir.join(name);
    fs::write(&path, source).expect("write approver source");
    path
}

fn sample_site(label: &str) -> ApprovalSiteInput {
    ApprovalSiteInput {
        site_name: label.to_string(),
        agent_context: "refund_bot".to_string(),
        declared_at_file: "examples/refund.cor".to_string(),
        declared_at_line: 42,
        budget_remaining_usd: 1.0,
        trace_run_id: "run-1".to_string(),
    }
}

#[test]
fn well_typed_approver_registers_and_evaluates() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "approver.cor",
        r#"
@budget($0.05)
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    if args.values[0] == "\"vip\"":
        return ApprovalDecision(true, "approved")
    return ApprovalDecision(false, "rejected")
"#,
    );

    register_approver_from_source(&path, 1.0).expect("register approver");
    let decision = evaluate_registered_approver(&sample_site("IssueRefund"), &[json!("vip")])
        .expect("evaluate approver")
        .expect("registered approver");
    assert!(decision.accepted);
    assert_eq!(decision.rationale.as_deref(), Some("approved"));

    clear_registered_approver();
}

#[test]
fn missing_approve_site_agent_is_rejected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "missing.cor",
        r#"
agent something_else() -> Bool:
    return true
"#,
    );

    let err = register_approver_from_source(&path, 1.0).expect_err("missing approve_site");
    assert_eq!(err.status, CorvidApproverLoadStatus::MissingAgent);
    assert!(err.message.contains("approve_site"));
}

#[test]
fn over_budget_approver_is_rejected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "over_budget.cor",
        r#"
@budget($2.00)
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    return ApprovalDecision(true, "approved")
"#,
    );

    let err = register_approver_from_source(&path, 1.0).expect_err("over-budget approver");
    assert_eq!(err.status, CorvidApproverLoadStatus::OverBudget);
    assert!(err.message.contains("exceeds host ceiling"));
}

#[test]
fn simulate_returns_decision_and_rationale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "simulate.cor",
        r#"
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    if site.label == "IssueRefund":
        return ApprovalDecision(false, "manual review")
    return ApprovalDecision(true, "approved")
"#,
    );

    let decision =
        simulate_approver_source(&path, "IssueRefund", "[1000]", 1.0).expect("simulate approver");
    assert!(!decision.accepted);
    assert_eq!(decision.rationale, "manual review");
}

/// An approver runs on the interpreter every program runs on, so it may
/// use the whole language: a duration, a method call, a loop and `match`.
/// Before, a smaller evaluator refused each of these at load. Registered
/// and simulated, it decides the same.
#[test]
fn an_approver_uses_the_whole_language() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "whole.cor",
        r#"
type Verdict:
    ok: Bool
    why: String

agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    limit = 5 minutes
    if limit != 5 minutes:
        return ApprovalDecision(false, "durations differ")
    long = 0
    for value in args.values:
        if value.length() > 6:
            long = long + 1
    verdict = Verdict(site.label.contains("Refund") and long == 0, "checked " + long.to_string())
    decision = match verdict.ok:
        true -> ApprovalDecision(true, verdict.why)
        false -> ApprovalDecision(false, verdict.why)
    return decision
"#,
    );

    let simulated = simulate_approver_source(&path, "IssueRefund", "[12, 34]", 1.0).expect("simulate");
    assert!(simulated.accepted, "{}", simulated.rationale);
    assert_eq!(simulated.rationale, "checked 0");
    let simulated = simulate_approver_source(&path, "IssueRefund", "[1234567]", 1.0).expect("simulate");
    assert!(!simulated.accepted);
    assert_eq!(simulated.rationale, "checked 1");

    register_approver_from_source(&path, 1.0).expect("register approver");
    let decision = evaluate_registered_approver(&sample_site("IssueRefund"), &[json!(1234567)])
        .expect("evaluate approver")
        .expect("registered approver");
    assert!(!decision.accepted);
    assert_eq!(decision.rationale.as_deref(), Some("checked 1"));
    clear_registered_approver();
}

/// Approver arithmetic is checked, as everywhere in Corvid: an overflow is
/// an error the host sees, never a wrapped value or a panic.
#[test]
fn approver_arithmetic_overflow_is_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "overflow.cor",
        r#"
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    most = 9223372036854775807
    big = most + most
    return ApprovalDecision(big > 0, "checked")
"#,
    );
    let err = simulate_approver_source(&path, "IssueRefund", "[]", 1.0).expect_err("overflow is an error");
    assert!(err.message.contains("overflow"), "{}", err.message);
}

/// An approver that itself asks for an approval is refused when it loads.
/// The check once read the overlay a host lists, whose `dangerous` mark is
/// cleared, so it never fired.
#[test]
fn an_approver_that_asks_for_approval_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_source(
        dir.path(),
        "asks.cor",
        r#"
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    approve Escalate(site.label)
    return ApprovalDecision(true, "escalated")
"#,
    );
    let err = register_approver_from_source(&path, 1.0).expect_err("an approver that asks for approval");
    assert_eq!(err.status, CorvidApproverLoadStatus::Unsafe, "{}", err.message);
    let err = simulate_approver_source(&path, "IssueRefund", "[]", 1.0).expect_err("simulated too");
    assert_eq!(err.status, CorvidApproverLoadStatus::Unsafe, "{}", err.message);
}
