//! Visible agent activity through a real `corvid serve` (agent activity
//! AA-1): a person reloads the history of the actions taken in their name,
//! with who asked, their own confirmation and what happened when it ran,
//! each kept apart, and the history survives a restart.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const CSRF_SECRET: &str = "corvid-test-csrf-secret-0123456789";

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

type Changed:
    card: Int
    revision: Int

action move_card(card: Int, to: String) -> Result<String, Changed> requires permission("board.edit"):
    assistants: confirm "Move a card to another column."
    if card == 7:
        return Err(Changed(7, 4))
    return Ok("moved " + card.to_string() + " to " + to)

traces: none
"#;

struct Served {
    child: Child,
    port: u16,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(dir: &Path) -> Served {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("serve")
        .arg(dir.join("main.cor"))
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let served = Served { child, port };
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(served.port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    served
}

fn seed_actor(data: &Path, actor: &str) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, AuthActor, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    auth.upsert_actor(AuthActor {
        id: actor.into(),
        tenant_id: "public".into(),
        display_name: actor.into(),
        actor_kind: "user".into(),
        auth_method: "oauth".into(),
        assurance_level: "aal1".into(),
        role_fingerprint: String::new(),
        permission_fingerprint: String::new(),
        created_ms: 0,
        updated_ms: 0,
    })
    .unwrap();
    auth.grant_actor_role(actor, "editor", 1).unwrap();
    let token = format!("token-{actor}");
    let binding = format!("csrf-{actor}");
    auth.create_session(SessionCreate {
        id: format!("session-{actor}"),
        actor_id: actor.into(),
        tenant_id: "public".into(),
        raw_token: token.clone(),
        issued_ms: 1,
        expires_ms: 9_000_000_000_000,
        csrf_binding_id: binding.clone(),
    })
    .unwrap();
    let csrf = mint_csrf_token(&binding, CSRF_SECRET.as_bytes()).unwrap();
    vec![
        ("Cookie".to_string(), format!("corvid_session={token}; corvid_csrf={csrf}")),
        ("X-CSRF-Token".to_string(), csrf),
    ]
}

fn request(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> Option<(u16, Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(stream, "{head}\r\n{body}").ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let status = raw.lines().next()?.split_whitespace().nth(1)?.parse().ok()?;
    let reply = raw.split("\r\n\r\n").nth(1).unwrap_or("");
    Some((status, serde_json::from_str(reply).unwrap_or(Value::String(reply.to_string()))))
}

fn call(served: &Served, method: &str, path: &str, body: Value, headers: &[(String, String)]) -> (u16, Value) {
    request(served.port, method, path, &body.to_string(), headers).expect("the request completes")
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), BOARD).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    (dir, data)
}

/// The acceptance case: an assistant asks to move card 7, the person
/// confirms, and the move fails because the card changed. The history keeps
/// who asked, the confirmation and the failed execution apart, and still
/// does after the server restarts.
#[test]
fn a_confirmed_request_that_failed_is_kept_apart_and_survives_a_restart() {
    let (dir, data) = project();
    let ana = seed_actor(&data, "ana");
    let served = start(dir.path());

    // The person's own move first, which succeeds.
    let (status, moved) = call(&served, "POST", "/actions/move_card", json!({"card": 3, "to": "Done"}), &ana);
    assert_eq!(status, 200, "{moved}");

    // Then the assistant's request, which waits for the person.
    let tool_call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "move_card", "arguments": {"card": 7, "to": "Done"}}});
    let (_, proposed) = call(&served, "POST", "/mcp", tool_call, &ana);
    let confirm = proposed["result"]["structuredContent"]["confirm"].as_str().expect("a confirmation is asked for").to_string();
    let (_, waiting) = call(&served, "GET", "/__activity", json!(null), &ana);
    let pending = &waiting["activity"][0];
    assert_eq!(pending["requested_by"]["kind"], "assistant", "{waiting}");
    assert_eq!(pending["confirmation"]["status"], "pending");
    assert_eq!(pending["execution"]["status"], "pending");

    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 200);
    let (status, history) = call(&served, "GET", "/__activity", json!(null), &ana);
    assert_eq!(status, 200, "{history}");
    let entries = history["activity"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{history}");
    let assistant = &entries[0];
    assert_eq!(assistant["action"], "move_card");
    assert_eq!(assistant["inputs"], json!({"card": 7, "to": "Done"}));
    assert_eq!(assistant["confirmation"]["status"], "confirmed");
    assert_eq!(assistant["confirmation"]["by"], "ana");
    assert_eq!(assistant["approval"], Value::Null, "no reviewer was needed");
    assert_eq!(assistant["execution"]["status"], "failed", "confirmed, and still failed: {assistant}");
    assert_eq!(assistant["execution"]["error"], json!({"card": 7, "revision": 4}), "the declared error, as the reply carries it: {assistant}");
    let own = &entries[1];
    assert_eq!(own["requested_by"], json!({"kind": "person"}));
    assert_eq!(own["confirmation"], Value::Null);
    assert_eq!(own["execution"]["status"], "succeeded");

    // One entry by its ID, then the same history after a restart.
    let id = assistant["id"].as_str().unwrap().to_string();
    let (status, one) = call(&served, "GET", &format!("/__activity/{id}"), json!(null), &ana);
    assert_eq!((status, &one["execution"]["status"]), (200, &json!("failed")));
    drop(served);
    let served = start(dir.path());
    let (status, again) = call(&served, "GET", "/__activity", json!(null), &ana);
    assert_eq!(status, 200);
    assert_eq!(again["activity"], history["activity"], "the history survives a restart");
}

/// A person sees only their own history, and lost access is enforced: the
/// reads refuse a session the revocation ended, and a confirmation after
/// the role is gone is refused and recorded so.
#[test]
fn another_persons_history_is_hidden_and_revoked_access_is_enforced() {
    let (dir, data) = project();
    let ana = seed_actor(&data, "ana");
    let bo = seed_actor(&data, "bo");
    let served = start(dir.path());

    let tool_call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "move_card", "arguments": {"card": 3, "to": "Done"}}});
    let (_, proposed) = call(&served, "POST", "/mcp", tool_call, &ana);
    let confirm = proposed["result"]["structuredContent"]["confirm"].as_str().unwrap().to_string();
    let (_, mine) = call(&served, "GET", "/__activity", json!(null), &ana);
    let id = mine["activity"][0]["id"].as_str().unwrap().to_string();

    let (_, theirs) = call(&served, "GET", "/__activity", json!(null), &bo);
    assert_eq!(theirs["activity"], json!([]), "bo sees none of ana's history");
    let (status, _) = call(&served, "GET", &format!("/__activity/{id}"), json!(null), &bo);
    assert_eq!(status, 404);

    let auth = corvid_runtime::SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    assert!(auth.revoke_actor_role("ana", "editor", 2).unwrap());
    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert!(status == 401 || status == 403, "a confirmation without the role is refused: {status}");
    let (status, _) = call(&served, "GET", "/__activity", json!(null), &ana);
    assert_eq!(status, 401, "revoking the role ended the session");
    let (status, _) = call(&served, "GET", "/__activity", json!(null), &[]);
    assert_eq!(status, 401, "the history needs a sign-in");
}

/// A grant for `move_card` at `confirm`, made by the person; its ID and
/// the headers an assistant presents with it.
fn grant(served: &Served, person: &[(String, String)]) -> (String, Vec<(String, String)>) {
    let (status, made) = call(
        served,
        "POST",
        "/__delegations",
        json!({"label": "Desk assistant", "actions": [{"action": "move_card", "mode": "confirm"}], "expires_in_secs": 3600}),
        person,
    );
    assert_eq!(status, 201, "{made}");
    let token = made["token"].as_str().unwrap().to_string();
    (made["id"].as_str().unwrap().to_string(), vec![("Authorization".to_string(), format!("Bearer {token}"))])
}

fn propose(served: &Served, assistant: &[(String, String)], card: i64) -> String {
    let tool_call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "move_card", "arguments": {"card": card, "to": "Done"}}});
    let (_, proposed) = call(served, "POST", "/mcp", tool_call, assistant);
    proposed["result"]["structuredContent"]["confirm"].as_str().unwrap_or_else(|| panic!("a confirmation is asked for: {proposed}")).to_string()
}

/// Agent activity AA-1b: a request waiting for its person survives a
/// restart of the server, and the person can still confirm it.
#[test]
fn a_waiting_request_survives_a_restart_and_can_still_be_confirmed() {
    let (dir, data) = project();
    let ana = seed_actor(&data, "ana");
    let served = start(dir.path());
    let (_, assistant) = grant(&served, &ana);
    let confirm = propose(&served, &assistant, 3);
    drop(served);

    let served = start(dir.path());
    let (status, answer) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 200, "the request survived the restart: {answer}");
    let (_, history) = call(&served, "GET", "/__activity", json!(null), &ana);
    let entry = &history["activity"][0];
    assert_eq!(entry["confirmation"]["status"], "confirmed", "{entry}");
    assert_eq!(entry["execution"]["status"], "succeeded", "{entry}");
    assert_eq!(entry["requested_by"]["label"], "Desk assistant");
}

/// B11-4: a request made under a grant the person revoked before deciding
/// is not confirmed: `410`, nothing runs, and the history says revoked.
#[test]
fn a_request_under_a_revoked_grant_is_refused_and_recorded() {
    let (dir, data) = project();
    let ana = seed_actor(&data, "ana");
    let served = start(dir.path());
    let (grant_id, assistant) = grant(&served, &ana);
    let confirm = propose(&served, &assistant, 3);
    let (status, _) = call(&served, "DELETE", &format!("/__delegations/{grant_id}"), json!(null), &ana);
    assert_eq!(status, 204);

    let (status, answer) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!((status, answer["error"].as_str()), (410, Some("grant_revoked")), "{answer}");
    let (_, history) = call(&served, "GET", "/__activity", json!(null), &ana);
    let entry = &history["activity"][0];
    assert_eq!(entry["confirmation"]["status"], "revoked", "{entry}");
    assert_eq!(entry["execution"]["status"], "refused", "nothing ran: {entry}");
    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 404, "a decided request is gone");
}
