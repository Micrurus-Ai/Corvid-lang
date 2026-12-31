//! Retried action calls answer once (RA-1) through a real `corvid serve`:
//! a call with an `Idempotency-Key` runs once, and its retry gets the kept
//! answer without running the action again, after a restart too. Misuse is
//! refused by name.

mod serve_support;

use serde_json::{json, Value};
use serve_support::{request, seed_actor, with, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action move_card(card: Int, to: String) -> String requires permission("board.edit"):
    return "moved " + card.to_string() + " to " + to

action ping() -> String requires anyone:
    return "pong"

traces: none
"#;

const DECLARED: &str = "server app:\n    retries answered for: 24 hours\n";

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(dir: &Path) -> (Served, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve")
            .arg(dir.join("main.cor"))
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .current_dir(dir),
    );
    (Served(child), port)
}

fn project(source: &str) -> (tempfile::TempDir, Vec<(String, String)>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    let ana = seed_actor(&dir.path().join("state"), "ana", "editor");
    (dir, ana)
}

fn post(port: u16, path: &str, input: Value, headers: &[(String, String)]) -> (u16, Vec<(String, String)>, Value) {
    request(port, "POST", path, &input.to_string(), headers).expect("the request completes")
}

fn history(port: u16, person: &[(String, String)]) -> usize {
    let (_, _, history) = request(port, "GET", "/__activity", "", person).unwrap();
    history["activity"].as_array().map_or(0, Vec::len)
}

#[test]
fn a_retried_call_answers_once_and_misuse_is_refused() {
    let (dir, ana) = project(&format!("{PROGRAM}\n{DECLARED}"));
    let (served, port) = start(dir.path());
    let keyed = with(&ana, ("Idempotency-Key", "move-3-done"));

    let (status, _, first) = post(port, "/actions/move_card", json!({"card": 3, "to": "Done"}), &keyed);
    assert_eq!(status, 200, "{first}");
    let (status, replay_headers, again) = post(port, "/actions/move_card", json!({"card": 3, "to": "Done"}), &keyed);
    assert_eq!((status, &again), (200, &first), "the retry gets the kept answer");
    assert!(replay_headers.iter().any(|(name, value)| name == "idempotent-replayed" && value == "true"), "{replay_headers:?}");
    assert_eq!(history(port, &ana), 1, "the action ran once");

    let (status, _, reused) = post(port, "/actions/move_card", json!({"card": 4, "to": "Done"}), &keyed);
    assert_eq!((status, reused["error"].as_str()), (422, Some("idempotency_key_reused")), "{reused}");

    let (status, _, anonymous) = post(port, "/actions/ping", json!({}), &[("Idempotency-Key".to_string(), "p1".to_string())]);
    assert_eq!((status, anonymous["error"].as_str()), (400, Some("retries_need_sign_in")), "{anonymous}");

    // Kept in the data directory, so a retry after a restart is still
    // answered once.
    drop(served);
    let (_served, port) = start(dir.path());
    let (status, _, after_restart) = post(port, "/actions/move_card", json!({"card": 3, "to": "Done"}), &keyed);
    assert_eq!((status, &after_restart), (200, &first), "kept across a restart");
    assert_eq!(history(port, &ana), 1, "still run once");
}

#[test]
fn a_key_to_a_server_that_keeps_no_answers_is_refused() {
    let (dir, ana) = project(&format!("{PROGRAM}\nserver app:\n    route GET \"/health\" -> json Bool:\n        return true\n"));
    let (_served, port) = start(dir.path());
    let (status, _, refused) = post(port, "/actions/move_card", json!({"card": 3, "to": "Done"}), &with(&ana, ("Idempotency-Key", "k")));
    assert_eq!((status, refused["error"].as_str()), (400, Some("retries_not_declared")), "{refused}");
    let (status, _, plain) = post(port, "/actions/move_card", json!({"card": 3, "to": "Done"}), &ana);
    assert_eq!(status, 200, "without a key the call runs as before: {plain}");
}

#[test]
fn a_keyed_call_to_a_busy_store_is_not_run_and_can_be_sent_again() {
    let (dir, ana) = project(&format!("{PROGRAM}\n{DECLARED}"));
    let (_served, port) = start(dir.path());
    let keyed = with(&ana, ("Idempotency-Key", "move-5-done"));
    let move_5 = json!({"card": 5, "to": "Done"});

    // Another process writes the store of kept answers for longer than a
    // call waits for it (five seconds).
    let other = rusqlite::Connection::open(dir.path().join("state").join("answered_calls.sqlite")).expect("the store is in the data directory");
    other.execute_batch("begin immediate").expect("the other process begins writing");
    let (status, _, busy) = post(port, "/actions/move_card", move_5.clone(), &keyed);
    assert_eq!((status, busy["error"].as_str()), (503, Some("store_busy")), "{busy}");
    assert_eq!(
        busy["detail"],
        "the store that keeps answers for retried calls is busy, so this call was not run; send it again with the same `Idempotency-Key`"
    );
    assert_eq!(history(port, &ana), 0, "the action did not run");

    // The other process finishes: the same call, sent again with the same
    // key, is the first and runs once.
    drop(other);
    let (status, _, first) = post(port, "/actions/move_card", move_5.clone(), &keyed);
    assert_eq!((status, &first), (200, &json!("moved 5 to Done")));
    let (status, replay_headers, again) = post(port, "/actions/move_card", move_5, &keyed);
    assert_eq!((status, &again), (200, &first));
    assert!(replay_headers.iter().any(|(name, value)| name == "idempotent-replayed" && value == "true"), "{replay_headers:?}");
    assert_eq!(history(port, &ana), 1, "the action ran once");
}
