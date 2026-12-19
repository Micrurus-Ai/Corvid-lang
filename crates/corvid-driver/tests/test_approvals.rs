//! A test says what is decided when its body reaches an `approve`, with
//! `approvals: approve all` or `approvals: deny all` as its first line.
//! A test that reaches one with no line fails and says what to write; it
//! never asks a person (market readiness, item 4: `corvid test` waited
//! on the keyboard for ever, so a run with no terminal never ended).

use corvid_driver::{run_tests_at_path, Runtime};
use corvid_runtime::approvals::UndeclaredCheckApprover;
use std::sync::Arc;

const REFUNDS: &str = "tool issue_refund(id: String) -> String dangerous

agent refund(id: String) -> String:
    approve IssueRefund(id)
    return issue_refund(id)

mock issue_refund(id: String) -> String:
    return \"refunded \" + id

tool close_account(id: String) -> String dangerous

agent close(id: String) -> String:
    approve CloseAccount(id)
    return close_account(id)

mock close_account(id: String) -> String:
    return \"closed \" + id
";

/// The runtime `corvid test` builds: nobody to ask.
fn runtime() -> Runtime {
    Runtime::builder().approver(Arc::new(UndeclaredCheckApprover)).build()
}

async fn run(tests: &str) -> corvid_driver::CorvidTestReport {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("refunds.cor");
    std::fs::write(&path, format!("{REFUNDS}\n{tests}")).expect("write");
    run_tests_at_path(&path, &runtime()).await.expect("the file runs")
}

#[tokio::test]
async fn a_test_that_approves_all_runs_past_the_approve() {
    let report = run("test refund_is_paid:\n    approvals: approve all\n    result = refund(\"o1\")\n    assert result == \"refunded o1\"\n").await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    assert!(report.tests[0].passed(), "{report:?}");
}

#[tokio::test]
async fn a_test_that_denies_all_is_stopped_at_the_approve() {
    let report = run("test refund_is_refused:\n    approvals: deny all\n    result = refund(\"o1\")\n    assert result == \"refunded o1\"\n").await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    assert!(!report.tests[0].passed(), "a denied approval does not run the tool: {report:?}");
    let reason = report.tests[0].setup_error.clone().unwrap_or_default();
    assert!(reason.to_lowercase().contains("denied"), "{reason}");
}

/// `assert <call> stops at <Label>` holds that a call was told no at that
/// approval and stopped there (readiness item 169): a denied approval can
/// be tested, as a given one can with `assert approved`.
#[tokio::test]
async fn a_test_can_hold_that_a_call_stopped_at_a_refused_approval() {
    let report = run("test refund_is_refused:
    approvals: deny all
    assert refund(\"o1\") stops at IssueRefund
").await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    assert!(report.tests[0].passed(), "{report:?}");
}

/// It fails, saying which, when the call did not stop there.
#[tokio::test]
async fn a_call_that_did_not_stop_at_the_approval_fails_saying_why() {
    let report = run(concat!(
        "test refund_ran:
    approvals: approve all
    assert refund(\"o1\") stops at IssueRefund

",
        "test another_approval:
    approvals: deny all
    assert close(\"a1\") stops at IssueRefund

",
        "test nothing_decided:
    assert refund(\"o1\") stops at IssueRefund
",
    ))
    .await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    let said = |index: usize| {
        let test = &report.tests[index];
        assert!(!test.passed(), "{test:?}");
        test.assertions[0].message.clone().unwrap_or_default()
    };
    assert_eq!(said(0), "the call did not stop at `IssueRefund`: it returned \"refunded o1\"");
    assert_eq!(said(1), "the call stopped at the approval `CloseAccount`, not at `IssueRefund`");
    let nothing = said(2);
    assert!(nothing.contains("approvals: deny all"), "a test with no line is told what to write: {nothing}");
}

/// The approval named must be one the program asks for.
#[tokio::test]
async fn an_approval_the_program_never_asks_for_is_refused_when_checked() {
    let report = run("test refund_is_refused:
    approvals: deny all
    assert refund(\"o1\") stops at IssueRefnud
").await;
    let found: Vec<String> = report.compile_diagnostics.iter().map(|d| d.message.clone()).collect();
    assert!(found.iter().any(|m| m.contains("IssueRefnud")), "{found:#?}");
}

/// An `approve` needs no dangerous tool behind it, and a test can hold
/// that such an approval stops the work too (readiness item 214: the
/// assertion was refused as naming an approval nothing asks for, though
/// the agent's own `approve` line asked for it).
const CONTRACTOR: &str = "agent call_out(id: String) -> String:
    approve CallContractor(id)
    return \"called \" + id
";

async fn run_contractor(tests: &str) -> corvid_driver::CorvidTestReport {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("contractor.cor");
    std::fs::write(&path, format!("{CONTRACTOR}\n{tests}")).expect("write");
    run_tests_at_path(&path, &runtime()).await.expect("the file runs")
}

#[tokio::test]
async fn a_test_can_hold_that_an_approval_with_no_dangerous_tool_stops_the_work() {
    let report = run_contractor("test nobody_is_called_without_a_yes:
    approvals: deny all
    assert call_out(\"c1\") stops at CallContractor
").await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    assert!(report.tests[0].passed(), "{report:?}");
}

#[tokio::test]
async fn an_approval_with_no_dangerous_tool_that_was_given_fails_the_assertion() {
    let report = run_contractor("test the_call_went_out:
    approvals: approve all
    assert call_out(\"c1\") stops at CallContractor
").await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    assert!(!report.tests[0].passed(), "{report:?}");
    assert_eq!(
        report.tests[0].assertions[0].message.clone().unwrap_or_default(),
        "the call did not stop at `CallContractor`: it returned \"called c1\""
    );
}

/// A misspelled label is still refused by name, with what to write.
#[tokio::test]
async fn a_misspelled_approval_with_no_dangerous_tool_is_still_refused_by_name() {
    let report = run_contractor("test nobody_is_called_without_a_yes:
    approvals: deny all
    assert call_out(\"c1\") stops at CallContracter
").await;
    let found: Vec<String> = report
        .compile_diagnostics
        .iter()
        .map(|d| format!("{} | {}", d.message, d.hint.clone().unwrap_or_default()))
        .collect();
    assert!(
        found.iter().any(|m| m.contains("`CallContracter`, which nothing in this program asks for")
            && m.contains("the name written after `approve`")),
        "{found:#?}"
    );
}

/// With no line the test fails at once, naming the approval and both
/// lines it can write. It does not wait for input.
#[tokio::test]
async fn a_test_that_says_nothing_fails_with_what_to_write() {
    let started = std::time::Instant::now();
    let report = run("test refund_is_paid:\n    result = refund(\"o1\")\n    assert result == \"refunded o1\"\n").await;
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "it did not wait for anyone");
    assert!(!report.tests[0].passed(), "{report:?}");
    let reason = report.tests[0].setup_error.clone().unwrap_or_default();
    assert!(reason.contains("approve IssueRefund"), "{reason}");
    assert!(reason.contains("approvals: approve all") && reason.contains("approvals: deny all"), "{reason}");
}

/// `approvals` is an ordinary name anywhere else, and a test that reaches
/// no `approve` needs no line.
#[tokio::test]
async fn the_word_approvals_is_still_a_name() {
    let report = run("test counts:\n    approvals = 2\n    assert approvals + 1 == 3\n").await;
    assert!(report.compile_diagnostics.is_empty(), "{:?}", report.compile_diagnostics);
    assert!(report.tests[0].passed(), "{report:?}");
}

#[tokio::test]
async fn the_line_must_say_all() {
    let report = run("test refund_is_paid:\n    approvals: approve\n    assert true\n").await;
    let found: Vec<String> = report.compile_diagnostics.iter().map(|d| d.message.clone()).collect();
    assert!(found.iter().any(|m| m.contains("approvals: approve all")), "{found:#?}");
}
