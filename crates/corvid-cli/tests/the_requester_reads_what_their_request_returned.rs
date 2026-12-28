//! The person who asked for something that needed approval reads what it
//! returned.
//!
//! A reviewer's approve call runs the held request, so the reviewer was the
//! only one answered with its result; the requester polled and read
//! `approved` (market readiness item 134). The answer is now kept with the
//! approval and the requester's read carries it. Design:
//! `docs/proposals/the-requester-reads-what-their-request-returned.md`.

mod serve_support;

use serde_json::{json, Value};
use serve_support::{request, seed_actor_with, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command};

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        viewer: "board.read"
        reviewer: "approvals.decide"

type Wiped:
    column: Int
    cards_removed: Int

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Wiped requires permission("board.edit"):
    approve WipeColumn(column)
    return Wiped(column, column * 10)
"#;

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(source: &Path, data: &Path) -> (Served, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve")
            .arg(source)
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", data)
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
    );
    (Served(child), port)
}

fn read(port: u16, who: &[(String, String)], address: &str) -> (u16, Value) {
    let (status, _, body) = request(port, "GET", address, "", who).expect("the server answers");
    (status, body)
}

#[test]
fn the_requester_reads_the_result_and_only_while_they_may_still_ask() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, BOARD).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let asked = seed_actor_with(&data, "editor-1", Some("editor"));
    let another = seed_actor_with(&data, "editor-2", Some("editor"));
    let reviewer = seed_actor_with(&data, "reviewer-1", Some("reviewer"));

    let (first, port) = serve(&source, &data);
    let (status, _, queued) = request(port, "POST", "/actions/wipe_column", &json!({"column": 4}).to_string(), &asked).unwrap();
    assert_eq!(status, 202, "{queued}");
    let address = format!("/__approvals/{}", queued["approval_id"].as_str().expect("an approval id"));

    // Before the decision there is nothing to read.
    let (_, waiting) = read(port, &asked, &address);
    assert_eq!(waiting["status"], "pending", "{waiting}");
    assert!(waiting.get("result").is_none(), "{waiting}");

    let (status, _, decided) = request(port, "POST", &format!("{address}/approve"), "", &reviewer).unwrap();
    assert_eq!(status, 200, "{decided}");
    let returned = json!({"column": 4, "cards_removed": 40});
    assert_eq!(decided["result"], returned, "{decided}");

    // The person who asked reads what their request returned, as the
    // reviewer was sent it.
    let (status, mine) = read(port, &asked, &address);
    assert_eq!((status, mine["status"].as_str()), (200, Some("approved")), "{mine}");
    assert_eq!(mine["result"], returned, "{mine}");
    // Still not the arguments, nor who they are to the system.
    assert!(mine.get("arguments").is_none() && mine.get("requester_actor_id").is_none(), "{mine}");

    // Someone else who may call the same action is refused, as before.
    let (status, other) = read(port, &another, &address);
    assert_eq!(status, 403, "{other}");
    assert!(!other.to_string().contains("cards_removed"), "{other}");

    // The result is kept beside the held requests, so it outlives a restart.
    drop(first);
    let (_second, port) = serve(&source, &data);
    let (_, mine) = read(port, &asked, &address);
    assert_eq!(mine["result"], returned, "after a restart: {mine}");
    // A reviewer who comes back to the request finds it too.
    let (_, whole) = read(port, &reviewer, &address);
    assert_eq!(whole["result"], returned, "{whole}");

    // Being let ask is not being let read the answer for ever: once the
    // requester may no longer call the action, they read that it was
    // approved and not what it returned. They are still a signed-in
    // person of this application, now with a role that only reads.
    let auth = corvid_runtime::SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    auth.grant_actor_role("editor-1", "viewer", 2).unwrap();
    assert!(auth.revoke_actor_role("editor-1", "editor", 3).unwrap());
    // A change of roles ends the sessions before it: the old one is refused.
    let (status, stale) = read(port, &asked, &address);
    assert_eq!(status, 401, "{stale}");
    // They sign in again, as the same person with their new roles.
    auth.create_session(corvid_runtime::SessionCreate {
        id: "session-editor-1-again".into(),
        actor_id: "editor-1".into(),
        tenant_id: "public".into(),
        raw_token: "token-editor-1-again".into(),
        issued_ms: 10,
        expires_ms: 9_000_000_000_000,
        csrf_binding_id: "csrf-editor-1-again".into(),
    })
    .unwrap();
    let asked = vec![("Cookie".to_string(), "corvid_session=token-editor-1-again".to_string())];
    let (status, mine) = read(port, &asked, &address);
    assert_eq!((status, mine["status"].as_str()), (200, Some("approved")), "{mine}");
    assert!(mine.get("result").is_none(), "{mine}");
    // The reviewer's read is unchanged.
    let (_, whole) = read(port, &reviewer, &address);
    assert_eq!(whole["result"], returned, "{whole}");
}
