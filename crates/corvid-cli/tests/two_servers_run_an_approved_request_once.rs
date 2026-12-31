//! Two servers sharing a data directory run an approved request once.
//!
//! Approving runs the held request before the decision is recorded. Each
//! server kept its own note of what it was deciding, so two approvals of
//! one request arriving together, one at each server, both found it
//! pending and both ran it: the second was answered `500` with
//! `handler_outcome: succeeded`, after doing the work a second time
//! (market readiness item 148). The decision is now begun in the approval
//! queue's own store, which both read.
//!
//! Each test starts two real `corvid serve` processes on one directory.

mod serve_support;

use serde_json::{json, Value};
use serve_support::{seed_actor_with as seed_actor, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

/// An action whose approved run takes as long as its prompt does.
const SLOW_WIPE: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

prompt describe(text: String) -> String:
    "Describe {text}."

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires permission("board.edit"):
    approve WipeColumn(column)
    note = describe("the column")
    return column
"#;

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One more server over the program and the data directory in `dir`,
/// whose prompt takes `run_ms` to answer.
fn serve(dir: &Path, run_ms: u64) -> Server {
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve").arg("--for-tests")
            .arg(dir.join("main.cor"))
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", json!({ "describe": "wiped" }).to_string())
            .env("CORVID_TEST_MOCK_LLM_LATENCY_MS", json!({ "describe": run_ms }).to_string())
            .current_dir(dir),
    );
    Server { child, port }
}

type Session = Vec<(String, String)>;

/// A directory holding the program and a data directory with an editor
/// and a reviewer signed in.
fn project() -> (tempfile::TempDir, Session, Session) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(dir.path().join("main.cor"), SLOW_WIPE).unwrap();
    let editor = seed_actor(&data, "editor-1", Some("editor"));
    let reviewer = seed_actor(&data, "reviewer-1", Some("reviewer"));
    (dir, editor, reviewer)
}

fn post(server: &Server, path: &str, body: &str, session: &Session) -> (u16, Value) {
    let (status, _, said) = serve_support::request_as(server.port, "POST", path, "application/json", body, session).expect("the request completes");
    (status, said)
}

/// Ask for the wipe at `server` and give the id of the approval it waits for.
fn held(server: &Server, editor: &Session) -> String {
    let (status, queued) = post(server, "/actions/wipe_column", &json!({ "column": 2 }).to_string(), editor);
    assert_eq!(status, 202, "{queued}");
    queued["approval_id"].as_str().expect("an approval id").to_string()
}

#[test]
fn a_second_servers_decision_waits_while_the_first_runs_the_request() {
    let (dir, editor, reviewer) = project();
    let first = serve(dir.path(), 2500);
    let second = serve(dir.path(), 2500);
    let id = held(&first, &editor);
    let decide = |server: &Server, verb: &str| post(server, &format!("/__approvals/{id}/{verb}"), "", &reviewer);

    std::thread::scope(|scope| {
        // The first server's approval runs the request, which takes over two seconds.
        let running = scope.spawn(|| decide(&first, "approve"));
        std::thread::sleep(Duration::from_millis(900));

        // The second server reads the same store: it does not run the
        // request, and a denial does not land while it runs.
        let (status, said) = decide(&second, "approve");
        assert_eq!((status, said["error"].as_str()), (409, Some("decision_in_progress")), "{said}");
        let (status, said) = decide(&second, "deny");
        assert_eq!((status, said["error"].as_str()), (409, Some("decision_in_progress")), "{said}");

        let (status, approved) = running.join().unwrap();
        assert_eq!(status, 200, "{approved}");
        assert_eq!(approved["result"], json!(2), "{approved}");
    });

    // Decided: the second server refuses a later approval as already
    // decided, and nothing ran twice.
    let (status, late) = decide(&second, "approve");
    assert_eq!((status, late["error"].as_str()), (409, Some("approval_already_decided")), "{late}");
}

#[test]
fn a_request_that_failed_is_given_back_and_the_other_server_can_approve_it() {
    let (dir, editor, reviewer) = project();
    let first = serve(dir.path(), 0);
    let id = held(&first, &editor);
    let decide = |server: &Server, verb: &str| post(server, &format!("/__approvals/{id}/{verb}"), "", &reviewer);

    // A server whose model has no answer for the prompt: its run fails.
    let (failing, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve").arg("--for-tests")
            .arg(dir.path().join("main.cor"))
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", dir.path().join("state"))
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_ANSWERS", "recorded")
            .current_dir(dir.path()),
    );
    let failing = Server { child: failing, port };
    let (status, failed) = decide(&failing, "approve");
    assert_eq!((status, failed["error"].as_str()), (500, Some("approved_execution_failed")), "{failed}");
    assert_eq!(failed["approval_status"], json!("pending"), "{failed}");

    // Given back, not left begun: the first server runs it.
    let (status, approved) = decide(&first, "approve");
    assert_eq!(status, 200, "{approved}");
    assert_eq!(approved["result"], json!(2), "{approved}");
}

#[test]
fn a_decision_whose_server_stopped_is_refused_to_approval_and_closed_by_a_denial() {
    let (dir, editor, reviewer) = project();
    let mut stopping = serve(dir.path(), 8000);
    let other = serve(dir.path(), 0);
    let id = held(&stopping, &editor);
    let decide = |server: &Server, verb: &str| post(server, &format!("/__approvals/{id}/{verb}"), "", &reviewer);

    // The first server begins the decision and is killed while the
    // request runs. Nobody knows whether the request ran.
    let port = stopping.port;
    let begun = {
        let (id, reviewer) = (id.clone(), reviewer.clone());
        std::thread::spawn(move || serve_support::request_as(port, "POST", &format!("/__approvals/{id}/approve"), "application/json", "", &reviewer))
    };
    std::thread::sleep(Duration::from_millis(900));
    let (status, said) = decide(&other, "approve");
    assert_eq!((status, said["error"].as_str()), (409, Some("decision_in_progress")), "while it lives: {said}");
    stopping.child.kill().unwrap();
    stopping.child.wait().unwrap();
    let _ = begun.join();

    // It is not pending again by itself: approving is refused, and says why.
    let (status, said) = decide(&other, "approve");
    assert_eq!((status, said["error"].as_str()), (409, Some("decision_interrupted")), "{said}");
    assert!(said["detail"].as_str().unwrap_or_default().contains("its request may have run"), "{said}");

    // A person's denial closes it.
    let (status, said) = decide(&other, "deny");
    assert_eq!((status, said["status"].as_str()), (200, Some("denied")), "{said}");
    let (status, late) = decide(&other, "approve");
    assert_eq!((status, late["error"].as_str()), (409, Some("approval_already_decided")), "{late}");
}
