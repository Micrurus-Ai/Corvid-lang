//! A reference app's writes run end to end by the operator's stated
//! choice (reference-app writes RW-1,
//! `docs/proposals/reference-app-writes-as-connectors.md`): its dangerous
//! writes are operations of a connector with `modes: [mock, real]`, so
//! `corvid serve --mode mock` approves and runs one, answering the mock
//! receipt, and serve refuses to start when no mode is named.

mod serve_support;

use serde_json::{json, Value};
use serve_support::{request, seed_actor_with, CSRF_SECRET};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn app_source(app: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/backend").join(app).join("src/main.cor")
}

fn serve_command(source: &Path, data: &Path, port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve")
        .arg(source)
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env_remove("HELPDESK_TOKEN")
        .stdout(Stdio::null());
    command
}

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
}

/// Serve `app` in mock mode, send its write `path` as one person, approve
/// it as a reviewer, and return the reviewer's reply.
fn approve_in_mock_mode(app: &str, path: &str, body: &Value) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let requester = seed_actor_with(&data, "requester-1", None);
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));
    let port = free_port();
    let _served = Served(serve_command(&app_source(app), &data, port).arg("--mode").arg("mock").spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "{app}: server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    let (status, _, queued) = request(port, "POST", path, &body.to_string(), &requester).unwrap();
    assert_eq!(status, 202, "{app}: the write waits for a reviewer: {queued}");
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();
    let (status, _, decided) = request(port, "POST", &format!("/__approvals/{id}/approve"), "", &reviewer).unwrap();
    assert_eq!(status, 200, "{app}: {decided}");
    assert_eq!(decided["result"]["status"], "mock", "{app}: the mock provider says it is a mock: {decided}");
    decided
}

fn envelope(fields: Value) -> Value {
    let mut body = json!({"tenant_id": "public", "actor_id": "requester-1", "approval_id": "a-1", "trace_id": "trace-1"});
    body.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    body
}

#[test]
fn a_support_refund_is_approved_and_answered_by_the_mock_helpdesk() {
    let decided = approve_in_mock_mode(
        "customer_support_agent",
        "/refunds/issue",
        &envelope(json!({"ticket_id": "T-42", "amount_cents": 1500})),
    );
    assert_eq!(decided["result"]["ticket_id"], "T-42", "{decided}");
}

#[test]
fn a_review_comment_is_approved_and_answered_by_the_mock_git_host() {
    let decided = approve_in_mock_mode(
        "code_maintenance_agent",
        "/comments/post",
        &envelope(json!({"issue_id": "I-7", "body_fingerprint": "sha256:abc"})),
    );
    assert_eq!(decided["result"]["issue_id"], "I-7", "{decided}");
}

#[test]
fn a_payment_intent_is_approved_and_answered_by_the_mock_payments_provider() {
    let decided = approve_in_mock_mode(
        "finance_operations_agent",
        "/payments/intents/submit",
        &envelope(json!({"source_account_id": "acct-1", "payee_fingerprint": "sha256:payee", "amount_cents": 2500, "currency": "USD"})),
    );
    assert_eq!(decided["result"]["intent_id"], "mock-intent-id", "{decided}");
}

#[test]
fn a_follow_up_email_is_approved_and_answered_by_the_mock_workspace() {
    let decided = approve_in_mock_mode(
        "personal_executive_agent",
        "/actions/follow-up/send",
        &envelope(json!({"thread_id": "th-1", "recipient": "sha256:recipient", "body_fingerprint": "sha256:body"})),
    );
    assert_eq!(decided["result"]["thread_id"], "th-1", "{decided}");
}

#[test]
fn a_shared_answer_is_approved_and_answered_by_the_mock_knowledge_hub() {
    let decided = approve_in_mock_mode(
        "personal_knowledge_agent",
        "/actions/share/chat",
        &envelope(json!({"answer_fingerprint": "sha256:answer", "channel_id": "ch-1"})),
    );
    assert_eq!(decided["result"]["channel_id"], "ch-1", "{decided}");
}

#[test]
fn serve_refuses_a_reference_app_whose_write_mode_is_not_named() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let out = serve_command(&app_source("customer_support_agent"), &data, free_port())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(!out.status.success(), "serve must not start without a connector mode");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("helpdesk") || stderr.contains("--mode"), "the refusal names the decision: {stderr}");
}
