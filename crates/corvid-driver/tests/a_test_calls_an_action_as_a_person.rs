//! A test calls an action as a signed-in person
//! (docs/proposals/a-test-calls-as-a-person.md, market readiness item 197).
//!
//! A test's `caller:` line says who is calling. Each call the test makes to
//! an action directly is decided by the action's `requires` as a server
//! decides a signed-in request, by the same function, before the action
//! does anything; an admitted call has its `Caller` filled in with the
//! person. These run each case through `corvid test`'s own entry point and
//! read the report.

use corvid_driver::{run_tests_at_path, Runtime};
use corvid_runtime::approvals::UndeclaredCheckApprover;
use std::sync::Arc;

const BOARD: &str = r#"database board:
    engine: sqlite
    location: "board.sqlite"

identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reader: "board.view"

table Note in board:
    key id: Int numbered
    author: String

action owner(by: Caller) -> String requires permission("board.edit"):
    return by.display_name

action write_note(by: Caller) -> Int requires permission("board.edit"):
    return Note.add(by.display_name).id

action where_from(by: Caller) -> String requires authenticated:
    return by.tenant

action archive(card: Int) -> String requires permission("board.edit"):
    return "archived " + card.to_string()

agent notes() -> Int:
    return Note.all().count()
"#;

const ANA: &str = "    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: [\"board.edit\"]\n";
const LEE: &str = "    caller:\n        id: \"lee\"\n        display_name: \"Lee\"\n        permissions: [\"board.view\"]\n";

/// The runtime `corvid test` builds: nobody to ask.
fn runtime() -> Runtime {
    Runtime::builder().approver(Arc::new(UndeclaredCheckApprover)).build()
}

async fn run(tests: &str) -> corvid_driver::CorvidTestReport {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("board.cor");
    std::fs::write(&path, format!("{BOARD}\n{tests}")).expect("write");
    let report = run_tests_at_path(&path, &runtime()).await.expect("the file runs");
    assert!(report.compile_diagnostics.is_empty(), "{:#?}", report.compile_diagnostics);
    report
}

/// Each test's failure messages, in order: the setup's, then each
/// assertion's that did not pass.
fn failures(report: &corvid_driver::CorvidTestReport, index: usize) -> Vec<String> {
    let test = &report.tests[index];
    test.setup_error
        .iter()
        .cloned()
        .chain(
            test.assertions
                .iter()
                .filter(|a| a.status != corvid_vm::TestAssertionStatus::Passed)
                .map(|a| a.message.clone().unwrap_or_default()),
        )
        .collect()
}

#[tokio::test]
async fn an_admitted_person_reaches_the_action_as_its_caller() {
    let report = run(&format!("test editor_takes_credit:\n{ANA}    assert owner() == \"Ana\"\n    assert archive(3) == \"archived 3\"\n")).await;
    assert!(report.tests[0].passed(), "{:#?}", failures(&report, 0));
}

#[tokio::test]
async fn a_person_without_the_permission_is_refused() {
    let report = run(&format!(
        "test reader_cannot:\n{LEE}    assert refused owner() because forbidden\n    assert refused archive(3) because forbidden\n"
    ))
    .await;
    assert!(report.tests[0].passed(), "an action with no `Caller` is decided too: {:#?}", failures(&report, 0));
}

#[tokio::test]
async fn nobody_signed_in_is_refused_where_a_person_is_needed() {
    let report = run("test visitor_must_sign_in:\n    caller: signed_out\n    assert refused owner() because signed_out\n    assert refused archive(3) because signed_out\n    assert refused where_from() because signed_out\n").await;
    assert!(report.tests[0].passed(), "{:#?}", failures(&report, 0));
}

#[tokio::test]
async fn a_role_grants_its_permissions_and_the_tenant_fills_the_caller() {
    let report = run(
        "test editor_by_role:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: []\n        roles: [\"editor\"]\n        tenant: \"acme\"\n    assert owner() == \"Ana\"\n    assert where_from() == \"acme\"\n\n\
         test no_tenant:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: []\n        roles: [\"reader\"]\n    assert where_from() == \"\"\n    assert refused owner() because forbidden\n",
    )
    .await;
    assert!(report.tests[0].passed(), "{:#?}", failures(&report, 0));
    assert!(report.tests[1].passed(), "a role that grants less does not admit: {:#?}", failures(&report, 1));
}

#[tokio::test]
async fn an_unexpected_refusal_fails_the_test_saying_who_lacked_what() {
    let report = run(&format!("test reader_expected_through:\n{LEE}    assert owner() == \"Lee\"\n\ntest visitor_in_setup:\n    caller: signed_out\n    name = owner()\n    assert name == \"\"\n")).await;
    assert!(!report.tests[0].passed());
    assert_eq!(failures(&report, 0), ["`owner` was refused: Lee lacks permission `board.edit`"]);
    assert!(!report.tests[1].passed());
    assert_eq!(failures(&report, 1), ["`owner` was refused: nobody is signed in"]);
}

#[tokio::test]
async fn assert_refused_fails_when_the_call_was_let_through_or_refused_for_the_other_reason() {
    let report = run(&format!(
        "test editor_was_not_refused:\n{ANA}    assert refused owner() because forbidden\n\ntest visitor_was_not_forbidden:\n    caller: signed_out\n    assert refused owner() because forbidden\n\ntest reader_was_signed_in:\n{LEE}    assert refused owner() because signed_out\n"
    ))
    .await;
    assert_eq!(failures(&report, 0), ["the call was not refused (forbidden): it was let through and returned \"Ana\""]);
    assert_eq!(failures(&report, 1), ["the call was refused, but not because forbidden: `owner` was refused: nobody is signed in"]);
    assert_eq!(
        failures(&report, 2),
        ["the call was refused, but not because signed_out: `owner` was refused: Lee lacks permission `board.edit`"]
    );
}

/// The test's own calls inside `parallel` are decided too. They ran for
/// anybody before: an action that takes no `Caller` answered a person it
/// refuses on a server, and the test passed.
#[tokio::test]
async fn a_call_in_a_parallel_arm_is_decided_for_the_caller() {
    let arms = "    parallel:\n        first = archive(1)\n        second = archive(2)\n    assert first == \"archived 1\"\n";
    let each = "    all = parallel for card in [1, 2], at most 2:\n        archive(card)\n    assert all.length() == 2\n";
    let own = "    parallel:\n        first = owner()\n        second = archive(2)\n    assert first == \"Ana\"\n";
    let report = run(&format!(
        "test reader_arms:\n{LEE}{arms}\ntest editor_arms:\n{ANA}{arms}\ntest reader_each:\n{LEE}{each}\ntest editor_each:\n{ANA}{each}\ntest editor_is_the_caller:\n{ANA}{own}"
    ))
    .await;
    let refused = ["`archive` was refused: Lee lacks permission `board.edit`"];
    assert_eq!(failures(&report, 0), refused);
    assert_eq!(failures(&report, 1), [""; 0]);
    assert_eq!(failures(&report, 2), refused);
    assert_eq!(failures(&report, 3), [""; 0]);
    assert_eq!(failures(&report, 4), [""; 0]);
}

/// `assert refused` is about the action it names. Lee may call `look`, and
/// is refused the action that makes its argument, so `look` was never
/// asked; the test passed before.
#[tokio::test]
async fn a_refused_argument_does_not_show_the_action_refused() {
    let report = run(&format!(
        "action look(what: String) -> String requires permission(\"board.view\"):\n    return what\n\ntest reader_may_look:\n{LEE}    assert refused look(archive(3)) because forbidden\n    assert refused archive(look(\"3\").length()) because forbidden\n"
    ))
    .await;
    assert_eq!(
        failures(&report, 0),
        ["the call was never made, because an argument's own call was refused first: `archive` was refused: Lee lacks permission `board.edit`"]
    );
}

#[tokio::test]
async fn a_refused_call_writes_nothing() {
    let report = run(&format!(
        "test reader_writes_nothing:\n{LEE}    assert refused write_note() because forbidden\n    assert notes() == 0\n\ntest editor_writes_one:\n{ANA}    assert write_note() == 1\n    assert notes() == 1\n"
    ))
    .await;
    assert!(report.tests[0].passed(), "the refusal comes before the action's write: {:#?}", failures(&report, 0));
    assert!(report.tests[1].passed(), "an admitted call writes: {:#?}", failures(&report, 1));
}

#[tokio::test]
async fn a_test_without_a_caller_line_calls_an_action_without_a_caller_as_before() {
    let report = run("test plain:\n    assert archive(3) == \"archived 3\"\n").await;
    assert!(report.tests[0].passed(), "{:#?}", failures(&report, 0));
}
