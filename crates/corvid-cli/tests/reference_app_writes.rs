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

#[test]
fn a_support_refund_is_approved_and_answered_by_the_mock_helpdesk() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let agent = seed_actor_with(&data, "agent-1", None);
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));
    let port = free_port();
    let _served = Served(serve_command(&app_source("customer_support_agent"), &data, port).arg("--mode").arg("mock").spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }

    let refund = json!({
        "tenant_id": "public", "actor_id": "agent-1", "ticket_id": "T-42",
        "amount_cents": 1500, "approval_id": "a-1", "trace_id": "trace-1"
    });
    let (status, _, queued) = request(port, "POST", "/refunds/issue", &refund.to_string(), &agent).unwrap();
    assert_eq!(status, 202, "a refund waits for a reviewer: {queued}");
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();

    let (status, _, decided) = request(port, "POST", &format!("/__approvals/{id}/approve"), "", &reviewer).unwrap();
    assert_eq!(status, 200, "{decided}");
    let receipt: &Value = &decided["result"];
    assert_eq!(receipt["ticket_id"], "T-42", "{decided}");
    assert_eq!(receipt["status"], "mock", "the mock helpdesk says it is a mock: {decided}");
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
