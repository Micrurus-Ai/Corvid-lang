//! A request asked for again while the first waits for approval joins the
//! first (readiness item 186, decided by the owner on 2026-12-17). A
//! person who pressed "Refund" twice meant one refund; a reviewer who
//! approved both would have paid twice.
//!
//! The same request is the same action or route, the same input as sent,
//! and the same person, while the first still waits. Anything else is a
//! request of its own. Both servers name a request by the one function
//! (`corvid_runtime::queue_approver::request_identity`), and the same steps
//! run against `corvid serve` and a built server.

mod serve_support;

use serde_json::json;
use serve_support::{request, seed_actor_with, CSRF_SECRET};
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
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

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_with_note(column: Int, note: String) -> Int requires permission("board.edit"):
    approve WipeColumn(column)
    return column
"#;

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn waiting(port: u16, reviewer: &[(String, String)]) -> Vec<serde_json::Value> {
    let (status, _, listed) = request(port, "GET", "/__approvals", "", reviewer).unwrap();
    assert_eq!(status, 200, "{listed}");
    listed["approvals"].as_array().cloned().or_else(|| listed.as_array().cloned()).unwrap_or_default()
}

#[test]
fn asking_again_while_the_first_waits_joins_it_on_both_servers() {
    for built in [false, true] {
        asking_again_while_the_first_waits_joins_it(built);
    }
}

fn asking_again_while_the_first_waits_joins_it(built: bool) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor_with(&data, "editor-1", Some("editor"));
    let other = seed_actor_with(&data, "editor-2", Some("editor"));
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));
    let mut command = if built {
        serve_support::built_server(dir.path())
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.arg("serve").arg(&source).arg("--listen").arg("127.0.0.1:0");
        command
    };
    command
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let _served = Served(child);
    let server = if built { "a built server" } else { "corvid serve" };
    let ask = |path: &str, body: serde_json::Value, who: &[(String, String)]| {
        let (status, _, answer) = request(port, "POST", path, &body.to_string(), who).unwrap();
        assert_eq!(status, 202, "{answer}");
        answer["approval_id"].as_str().expect("an approval id").to_string()
    };

    // Asked twice: one request waits, and the second answer is the first.
    let first = ask("/actions/wipe_column", json!({"column": 4}), &editor);
    let again = ask("/actions/wipe_column", json!({"column": 4}), &editor);
    assert_eq!(again, first, "{server}: the same request asked again joins the one that waits");
    let listed = waiting(port, &reviewer);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["asked_again"], 1, "{server}: the reviewer sees it was asked again: {listed:?}");

    // A different input, or the same input from someone else, is a
    // request of its own.
    let other_column = ask("/actions/wipe_column", json!({"column": 5}), &editor);
    assert_ne!(other_column, first);
    let other_person = ask("/actions/wipe_column", json!({"column": 4}), &other);
    assert_ne!(other_person, first);

    // What the approval shows can be the same while the input differs:
    // each is its own request, so neither input is lost.
    let noted = ask("/actions/wipe_with_note", json!({"column": 7, "note": "first"}), &editor);
    let renoted = ask("/actions/wipe_with_note", json!({"column": 7, "note": "second"}), &editor);
    assert_ne!(noted, renoted, "a different input is never merged into the waiting request");
    assert_eq!(waiting(port, &reviewer).len(), 5);

    // Once the first is decided, asking again is a new request.
    let (status, _, denied) = request(port, "POST", &format!("/__approvals/{first}/deny"), "", &reviewer).unwrap();
    assert_eq!(status, 200, "{denied}");
    let after = ask("/actions/wipe_column", json!({"column": 4}), &editor);
    assert_ne!(after, first, "a decided request is not joined");

    // The joined request runs once, with the input it was held with.
    let (status, _, decided) = request(port, "POST", &format!("/__approvals/{after}/approve"), "", &reviewer).unwrap();
    assert_eq!((status, &decided["result"]), (200, &json!(40)), "{server}: {decided}");
}
