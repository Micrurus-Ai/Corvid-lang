//! Visible agent activity through a real `corvid serve` (agent activity
//! AA-1): a person reloads the history of the actions taken in their name,
//! with who asked, their own confirmation and what happened when it ran,
//! each kept apart, and the history survives a restart.

mod serve_support;

use serde_json::{json, Value};
use serve_support::CSRF_SECRET;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};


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
    Served { child, port }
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
    // The page decides it from the history: the entry names the request the
    // assistant was told waits, and when it expires.
    let waiting_id = pending["confirmation"]["id"].as_str().expect("a waiting request is named");
    assert_eq!(confirm, format!("/__confirmations/{waiting_id}/confirm"));
    assert!(pending["confirmation"]["expires_ms"].as_u64().is_some(), "{pending}");

    // The confirmed request runs the action, which returns an error: the
    // answer carries the action's status, as a direct call's does.
    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 422);
    let (status, history) = call(&served, "GET", "/__activity", json!(null), &ana);
    assert_eq!(status, 200, "{history}");
    let entries = history["activity"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{history}");
    let assistant = &entries[0];
    assert_eq!(assistant["action"], "move_card");
    assert_eq!(assistant["inputs"], json!({"card": 7, "to": "Done"}));
    assert_eq!(assistant["confirmation"]["status"], "confirmed");
    assert_eq!(assistant["confirmation"]["by"], "ana");
    assert_eq!(assistant["confirmation"].get("id"), None, "a decided request is no longer named: {assistant}");
    assert_eq!(assistant["approval"], Value::Null, "no reviewer was needed");
    assert_eq!(assistant["execution"]["status"], "returned", "confirmed, and the action returned its declared error: {assistant}");
    assert_eq!(assistant["execution"]["error"], json!({"card": 7, "revision": 4}), "the declared error, as the reply carries it: {assistant}");
    let own = &entries[1];
    assert_eq!(own["requested_by"], json!({"kind": "person"}));
    assert_eq!(own["confirmation"], Value::Null);
    assert_eq!(own["execution"]["status"], "succeeded");

    // One entry by its ID, then the same history after a restart.
    let id = assistant["id"].as_str().unwrap().to_string();
    let (status, one) = call(&served, "GET", &format!("/__activity/{id}"), json!(null), &ana);
    assert_eq!((status, &one["execution"]["status"]), (200, &json!("returned")));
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

    // A list reads its `limit`, and refuses one that is not a number as any
    // other query field is refused.
    let (status, one) = call(&served, "GET", "/__activity?limit=1", json!(null), &ana);
    assert_eq!((status, one["activity"].as_array().map(Vec::len)), (200, Some(1)));
    let (status, refused) = call(&served, "GET", "/__activity?limit=many", json!(null), &ana);
    assert_eq!(status, 400);
    assert_eq!(refused, json!({ "error": "invalid_query", "detail": "`limit`: Write a whole number." }));

    let auth = corvid_runtime::SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    assert!(auth.revoke_actor_role("ana", "editor", 2).unwrap());
    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert!(status == 401 || status == 403, "a confirmation without the role is refused: {status}");
    let (status, _) = call(&served, "GET", "/__activity", json!(null), &ana);
    assert_eq!(status, 401, "revoking the role ended the session");
    let (status, _) = call(&served, "GET", "/__activity", json!(null), &[]);
    assert_eq!(status, 401, "the history needs a sign-in");
}

/// The person confirms after losing the action's permission while their
/// session stays open: the request is spent, so the history says they
/// confirmed it and it did not run, and names no request still waiting.
#[test]
fn a_confirmation_refused_for_lost_permission_is_spent_in_the_history() {
    let (dir, data) = project();
    let ana = seed_actor(&data, "ana");
    let served = start(dir.path());
    let tool_call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "move_card", "arguments": {"card": 3, "to": "Done"}}});
    let (_, proposed) = call(&served, "POST", "/mcp", tool_call, &ana);
    let confirm = proposed["result"]["structuredContent"]["confirm"].as_str().unwrap().to_string();

    // Take the role away in the store, as an administrator's tool would,
    // without ending the session.
    let auth = rusqlite::Connection::open(data.join("auth.sqlite")).unwrap();
    auth.execute("delete from auth_actor_roles where actor_id = 'ana' and role = 'editor'", []).unwrap();
    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 403, "the action's own permission is checked afresh");

    let (_, history) = call(&served, "GET", "/__activity", json!(null), &ana);
    let entry = &history["activity"][0];
    assert_eq!(entry["confirmation"]["status"], "confirmed", "{entry}");
    assert_eq!(entry["confirmation"].get("id"), None, "no request waits any more: {entry}");
    assert_eq!(entry["execution"]["status"], "refused", "{entry}");
    let (status, _) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 404, "the request was spent");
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

/// B11-4: revoking a grant ends every request made under it at once: the
/// history says revoked before anyone decides, nothing runs, and the
/// confirm link answers as for any decided request.
#[test]
fn revoking_a_grant_ends_the_requests_made_under_it() {
    let (dir, data) = project();
    let ana = seed_actor(&data, "ana");
    let served = start(dir.path());
    let (grant_id, assistant) = grant(&served, &ana);
    let confirm = propose(&served, &assistant, 3);
    let (status, _) = call(&served, "DELETE", &format!("/__delegations/{grant_id}"), json!(null), &ana);
    assert_eq!(status, 204);

    let (_, history) = call(&served, "GET", "/__activity", json!(null), &ana);
    let entry = &history["activity"][0];
    assert_eq!(entry["confirmation"]["status"], "revoked", "ended when the grant was revoked: {entry}");
    assert_eq!(entry["execution"]["status"], "refused", "nothing ran: {entry}");
    let (status, answer) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 404, "a decided request is gone: {answer}");
}

fn seed_actor(data: &Path, actor: &str) -> Vec<(String, String)> {
    serve_support::seed_actor(data, actor, "editor")
}

/// The reply's status and body, without its headers.
fn request(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> Option<(u16, Value)> {
    serve_support::request(port, method, path, body, headers).map(|(status, _, body)| (status, body))
}
