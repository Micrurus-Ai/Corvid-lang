//! A request held for approval survives a restart (durable held requests
//! HR-1, `docs/proposals/durable-held-requests.md`): with a data directory,
//! the request is stored beside its approval, so approving it after
//! `corvid serve` restarts still runs what was asked.

mod serve_support;

use serde_json::json;
use serve_support::{request, seed_actor_with, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const APPROVED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires permission("board.edit"):
    approve WipeColumn(column)
    return column * 10
"#;

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(source: &Path, data: &Path, port: u16) -> Served {
    let child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("serve")
        .arg(source)
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let served = Served(child);
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    served
}

fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
}

#[test]
fn an_approval_decided_after_a_restart_runs_the_request_it_held() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, APPROVED).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor_with(&data, "editor-1", Some("editor"));
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));

    let port = free_port();
    let first = serve(&source, &data, port);
    let (status, _, queued) = request(port, "POST", "/actions/wipe_column", &json!({"column": 4}).to_string(), &editor).unwrap();
    assert_eq!(status, 202, "{queued}");
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();
    drop(first);

    let port = free_port();
    let _second = serve(&source, &data, port);
    let (status, _, decided) = request(port, "POST", &format!("/__approvals/{id}/approve"), "", &reviewer).unwrap();
    assert_eq!(status, 200, "the held request outlived the restart: {decided}");
    assert_eq!(decided["result"], json!(40), "it ran with the arguments it was held with: {decided}");
}

#[test]
fn a_held_request_the_program_no_longer_reads_does_not_run() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, APPROVED).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor_with(&data, "editor-1", Some("editor"));
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));

    let port = free_port();
    let first = serve(&source, &data, port);
    let (_, _, queued) = request(port, "POST", "/actions/wipe_column", &json!({"column": 4}).to_string(), &editor).unwrap();
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();
    drop(first);

    // The action now takes a different argument: the held one must not run.
    std::fs::write(&source, APPROVED.replace("wipe_column(column: Int)", "wipe_column(column: String)").replace("return column * 10", "return 0")).unwrap();
    let port = free_port();
    let _second = serve(&source, &data, port);
    let (status, _, decided) = request(port, "POST", &format!("/__approvals/{id}/approve"), "", &reviewer).unwrap();
    assert_eq!(status, 409, "{decided}");
    assert_eq!(decided["error"], "held_request_changed", "{decided}");
}

/// A reviewer's yes never lends the requester authority they have lost
/// (HR-2): the requester's roles are read again at approve time.
#[test]
fn a_requester_who_lost_access_has_their_held_request_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, APPROVED).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor_with(&data, "editor-1", Some("editor"));
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));

    let port = free_port();
    let _served = serve(&source, &data, port);
    let (_, _, queued) = request(port, "POST", "/actions/wipe_column", &json!({"column": 4}).to_string(), &editor).unwrap();
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();

    let auth = corvid_runtime::SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    assert!(auth.revoke_actor_role("editor-1", "editor", 2).unwrap());

    let (status, _, decided) = request(port, "POST", &format!("/__approvals/{id}/approve"), "", &reviewer).unwrap();
    assert_eq!(status, 403, "{decided}");
    assert_eq!(decided["error"], "requester_lost_access", "{decided}");
}

/// An approval denied from the command line drops its held request
/// (HR-3): a decided approval never runs, so its request is not kept.
#[test]
fn an_approval_denied_from_the_command_line_drops_its_held_request() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, APPROVED).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor_with(&data, "editor-1", Some("editor"));

    let port = free_port();
    let served = serve(&source, &data, port);
    let (_, _, queued) = request(port, "POST", "/actions/wipe_column", &json!({"column": 4}).to_string(), &editor).unwrap();
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();
    drop(served);

    let held = |id: &str| -> i64 {
        rusqlite::Connection::open(data.join("held_requests.sqlite"))
            .unwrap()
            .query_row("select count(*) from held_requests where approval_id = ?1", [id], |row| row.get(0))
            .unwrap()
    };
    assert_eq!(held(&id), 1, "the request is held while its approval waits");

    let denied = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["approvals", "deny", "--tenant", "public", "--actor", "reviewer-1", "--role", "reviewer", &id])
        .env("CORVID_SERVE_DATA_DIR", &data)
        .output()
        .unwrap();
    assert!(denied.status.success(), "{}", String::from_utf8_lossy(&denied.stderr));
    assert_eq!(held(&id), 0, "the decided approval's request is gone");
}
