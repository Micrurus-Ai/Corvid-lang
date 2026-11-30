//! Undo a reversible change through a real `corvid serve` (agent activity
//! AA-2), with the board's own `move_card`: undo restores the card; a newer
//! edit by another editor makes the undo a typed conflict and the edit is
//! kept; and undo after the person's access is revoked is refused.
//!
//! The board is made the way a person makes it: `corvid new board`,
//! `corvid migrate up`, and `corvid run` to seed its first card.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const CSRF_SECRET: &str = "corvid-test-csrf-secret-0123456789";
const TENANT: &str = "project";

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

fn corvid(dir: &Path, args: &[&str]) {
    let status = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).env("CORVID_SERVE_DATA_DIR", dir.join("sessions")).status().unwrap();
    assert!(status.success(), "corvid {args:?}");
}

/// A new board, migrated and seeded with its first card.
fn board() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    corvid(dir.path(), &["new", "board"]);
    let root = dir.path().join("board");
    corvid(&root, &["migrate", "up", "--database", "board.sqlite"]);
    corvid(&root, &["run", "src/main.cor", "--target", "interp"]);
    std::fs::create_dir_all(root.join("sessions")).unwrap();
    (dir, root)
}

fn serve(root: &Path) -> Served {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["serve", "src/main.cor", "--listen"])
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_SERVE_DATA_DIR", root.join("sessions"))
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .current_dir(root)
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

fn seed_editor(root: &Path, actor: &str) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, AuthActor, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(root.join("sessions/auth.sqlite")).unwrap();
    auth.upsert_actor(AuthActor {
        id: actor.into(),
        tenant_id: TENANT.into(),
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
        tenant_id: TENANT.into(),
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

/// Card 1 as the database holds it: its column and revision.
fn card(root: &Path) -> (String, i64) {
    let db = rusqlite::Connection::open(root.join("board.sqlite")).unwrap();
    let (column, revision): (String, i64) = db.query_row(r#"SELECT "column", revision FROM Card WHERE id = 1"#, [], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
    let column: Value = serde_json::from_str(&column).unwrap();
    (column["variant"].as_str().unwrap().to_string(), revision)
}

fn move_card(served: &Served, to: &str, revision: i64, headers: &[(String, String)]) -> (u16, Value) {
    let to = json!({"tag": "variant", "type": "Column", "variant": to, "fields": []});
    call(served, "POST", "/actions/move_card", json!({"card": 1, "to": to, "position": 0, "revision": revision}), headers)
}

/// The newest entry in the person's history.
fn latest(served: &Served, headers: &[(String, String)]) -> Value {
    let (status, history) = call(served, "GET", "/__activity", json!(null), headers);
    assert_eq!(status, 200, "{history}");
    history["activity"][0].clone()
}

#[test]
fn undo_restores_the_card_and_keeps_a_newer_edit_as_a_conflict() {
    let (_dir, root) = board();
    let ana = seed_editor(&root, "ana");
    let bo = seed_editor(&root, "bo");
    let served = serve(&root);
    let (column, start) = card(&root);
    assert_eq!(column, "Planned");

    // Ana moves the card, then undoes it: it is back where it was.
    let (status, moved) = move_card(&served, "Done", start, &ana);
    assert_eq!(status, 200, "{moved}");
    let entry = latest(&served, &ana);
    assert_eq!(entry["execution"]["status"], "succeeded", "{entry}");
    assert_eq!(entry["undo"], json!({"available": true}), "a table-only change is reversible: {entry}");
    let id = entry["id"].as_str().unwrap().to_string();
    let (status, undone) = call(&served, "POST", &format!("/__activity/{id}/undo"), json!({}), &ana);
    assert_eq!(status, 200, "{undone}");
    assert_eq!(undone["undo"]["status"], "undone", "{undone}");
    let (column, revision) = card(&root);
    assert_eq!(column, "Planned", "undo restores the column");
    assert!(revision > start + 1, "undo is a change of its own, at a new revision");
    let (status, again) = call(&served, "POST", &format!("/__activity/{id}/undo"), json!({}), &ana);
    assert_eq!(status, 422, "a change is undone once: {again}");

    // Ana moves it again; Bo then moves it on. Ana's undo finds Bo's newer
    // edit: a typed conflict, and Bo's edit is kept.
    let (_, current) = card(&root);
    let (status, _) = move_card(&served, "InProgress", current, &ana);
    assert_eq!(status, 200);
    let id = latest(&served, &ana)["id"].as_str().unwrap().to_string();
    let (_, after_ana) = card(&root);
    let (status, _) = move_card(&served, "Done", after_ana, &bo);
    assert_eq!(status, 200);
    let (status, conflict) = call(&served, "POST", &format!("/__activity/{id}/undo"), json!({}), &ana);
    assert_eq!(status, 409, "{conflict}");
    assert_eq!((conflict["type"].as_str(), conflict["variant"].as_str()), (Some("Conflict"), Some("Changed")), "{conflict}");
    assert_eq!(conflict["fields"][0]["column"]["variant"], "Done", "the conflict carries the current card: {conflict}");
    assert_eq!(card(&root).0, "Done", "Bo's newer edit is kept");
    let entry = latest(&served, &ana);
    assert_eq!(entry["undo"]["status"], "conflict", "{entry}");
}

#[test]
fn undo_after_access_is_revoked_is_refused() {
    let (_dir, root) = board();
    let ana = seed_editor(&root, "ana");
    let served = serve(&root);
    let (_, start) = card(&root);
    let (status, _) = move_card(&served, "Done", start, &ana);
    assert_eq!(status, 200);
    let id = latest(&served, &ana)["id"].as_str().unwrap().to_string();
    let auth = corvid_runtime::SessionAuthRuntime::open(root.join("sessions/auth.sqlite")).unwrap();
    assert!(auth.revoke_actor_role("ana", "editor", 2).unwrap());
    let (status, _) = call(&served, "POST", &format!("/__activity/{id}/undo"), json!({}), &ana);
    assert!(status == 401 || status == 403, "undo rechecks the person's authority: {status}");
    assert_eq!(card(&root).0, "Done", "nothing was undone");
}
