//! A store that fails says why in the server's log, and not in the answer.
//! The store's own words name its tables, its columns and the statement it
//! was given: they are the operator's to read, and no caller's. The answers
//! once carried them, on `corvid serve` and on a built server alike.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action move_card(card: Int) -> Int requires permission("board.edit"):
    assistants: confirm "Move a card."
    return card

traces: none

server app:
    retries answered for: 24 hours
"#;

/// Start `command` with its data in `data`, and answer what the four calls
/// got, in order, and what the server then had in its log.
fn answers_and_log(mut command: Command, data: &Path) -> (Vec<(u16, Value)>, String) {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    // Each store's table is there and is not the one the server knows, as
    // when another program wrote the file.
    let auth = rusqlite::Connection::open(data.join("auth.sqlite")).unwrap();
    auth.execute_batch("drop table auth_delegations; create table auth_delegations (id text, actor_id text);").unwrap();
    drop(auth);
    let kept = rusqlite::Connection::open(data.join("answered_calls.sqlite")).unwrap();
    kept.execute_batch("create table answered_calls (other integer);").unwrap();
    drop(kept);

    command
        .stderr(Stdio::piped())
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let mut server = Stopped(child);
    let grant = json!({ "label": "Desk", "actions": [{ "action": "move_card", "mode": "confirm" }], "expires_in_secs": 60 }).to_string();
    let keyed = serve_support::with(&ana, ("Idempotency-Key", "move-1"));
    let answers = [
        ("GET", "/__delegations", String::new(), &ana),
        ("POST", "/__delegations", grant, &ana),
        ("DELETE", "/__delegations/grant_1", String::new(), &ana),
        ("POST", "/actions/move_card", json!({ "card": 1 }).to_string(), &keyed),
    ]
    .map(|(method, path, body, headers)| {
        let (status, _, body) = serve_support::request(port, method, path, &body, headers).expect("the server answers");
        (status, body)
    });
    let _ = server.0.kill();
    let _ = server.0.wait();
    let mut log = String::new();
    std::io::Read::read_to_string(&mut server.0.stderr.take().unwrap(), &mut log).unwrap();
    (answers.to_vec(), log)
}

/// A server, stopped when this is dropped.
struct Stopped(Child);

impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn both_servers_tell_the_caller_a_store_failed_and_the_log_why() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());

    let grants = json!({ "error": "store_failed", "detail": "the store that keeps grants failed; the server log has the details" });
    let expected = vec![
        (500, grants.clone()),
        (400, json!({ "error": "invalid_grant", "detail": "the grant could not be kept; the server log has the details" })),
        (500, grants),
        (500, json!({ "error": "store_failed", "detail": "the store that keeps answers for retried calls failed, so this call was not run; the server log has the details" })),
    ];
    let servers = [("corvid serve", serve, "serve-state"), ("the built server", serve_support::built_server(dir.path()), "built-state")];
    let told = servers.map(|(server, command, data)| {
        let (answers, log) = answers_and_log(command, &dir.path().join(data));
        (server, answers, log)
    });
    // Compared together, so a failure shows what each server said.
    let answers: Vec<_> = told.iter().map(|(server, answers, _)| (*server, answers.clone())).collect();
    assert_eq!(answers, vec![("corvid serve", expected.clone()), ("the built server", expected)]);
    for (server, _, log) in &told {
        for (failed, cause) in [
            ("GET /__delegations failed (store_failed): ", "no such column"),
            ("POST /__delegations failed (store_failed): ", "no column named"),
            ("DELETE /__delegations/{id} failed (store_failed): ", "no such column"),
            ("POST /actions/move_card failed (store_failed): ", "no such column"),
        ] {
            assert!(log.lines().any(|line| line.contains(failed) && line.contains(cause)), "{server} says why `{failed}` in its log:\n{log}");
        }
    }
}
