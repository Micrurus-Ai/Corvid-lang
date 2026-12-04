//! The runtime alone holds no evaluator for an approver loaded from
//! source: the interpreter depends on the runtime, so it is installed from
//! above (`corvid-native-runtime`, the driver). Without it, loading is
//! refused by name, never run on something smaller. The approver tests
//! that run one live in `corvid-native-runtime/tests/approval_bridge.rs`.

use corvid_runtime::approver_bridge::{register_approver_from_source, simulate_approver_source, CorvidApproverLoadStatus};

#[test]
fn without_an_evaluator_an_approver_is_refused_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("approver.cor");
    std::fs::write(
        &path,
        "agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:\n    return ApprovalDecision(true, \"approved\")\n",
    )
    .unwrap();
    let err = register_approver_from_source(&path, 1.0).expect_err("no evaluator");
    assert_eq!(err.status, CorvidApproverLoadStatus::NoEvaluator);
    assert!(err.message.contains("corvid-native-runtime"), "{}", err.message);
    let err = simulate_approver_source(&path, "IssueRefund", "[]", 1.0).expect_err("no evaluator");
    assert_eq!(err.status, CorvidApproverLoadStatus::NoEvaluator);
}
