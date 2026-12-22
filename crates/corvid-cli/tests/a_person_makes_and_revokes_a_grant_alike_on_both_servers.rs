//! A person grants an assistant some of their actions, lists their grants
//! and revokes one, alike on both servers. A program whose `identity`
//! block declares `delegation: up_to` serves `/__delegations` under
//! `corvid serve` and as a built server; the same calls get the same
//! answers from each, every refusal included, and a grant made on the
//! built server is the one its assistant then calls with.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action pin_card(card: Int, by: Caller) -> String requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    return by.id + " pinned it"

action tag_card(card: Int) -> Int requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return card

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

traces: none

agent main() -> String:
    return "board"
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

fn serve(dir: &Path, data: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

fn built(dir: &Path, data: &Path) -> Running {
    let mut command = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

/// A call's status and its body, with what differs by run (a grant's id,
/// its token and its times) masked, so two servers can be compared.
fn send(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> (u16, Value) {
    let (status, _, mut body) = serve_support::request(port, method, path, body, headers).expect("the server answers");
    mask(&mut body);
    (status, body)
}

fn mask(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                if matches!(name.as_str(), "id" | "token" | "issued_ms" | "expires_ms") {
                    *field = json!("<varies>");
                } else {
                    mask(field);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(mask),
        _ => {}
    }
}

/// The person's headers without the CSRF token a change must carry.
fn without_csrf(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers.iter().filter(|(name, _)| !name.eq_ignore_ascii_case("x-csrf-token")).cloned().collect()
}

fn grant(actions: Value, expires_in_secs: Value) -> String {
    json!({ "label": "Desk assistant", "actions": actions, "expires_in_secs": expires_in_secs }).to_string()
}

/// Everything one server answers, in order.
fn the_calls(port: u16, data: &Path) -> Vec<(String, (u16, Value))> {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let carol = serve_support::seed_actor_with(data, "carol", None);
    let both = json!([{ "action": "pin_card", "mode": "allow" }, { "action": "tag_card", "mode": "confirm" }]);
    let pin = json!([{ "action": "pin_card", "mode": "allow" }]);
    let mut seen = Vec::new();
    let mut record = |what: &str, answer: (u16, Value)| seen.push((what.to_string(), answer));

    // A grant made, its token shown once.
    let (status, _, made) = serve_support::request(port, "POST", "/__delegations", &grant(both.clone(), json!(3600)), &ana).expect("the server answers");
    assert_eq!(status, 201, "{made}");
    let id = made["id"].as_str().expect("an id").to_string();
    let token = made["token"].as_str().expect("a token").to_string();
    assert!(token.starts_with("cdg_"), "a grant's token says it is one");
    assert_eq!(made["expires_ms"].as_u64().unwrap() - made["issued_ms"].as_u64().unwrap(), 3_600_000, "{made}");
    let mut shown = made.clone();
    mask(&mut shown);
    record("made", (status, shown));

    // Each refusal of a grant that cannot be made.
    record("not JSON", send(port, "POST", "/__delegations", "{", &ana));
    record("no label", send(port, "POST", "/__delegations", &json!({ "label": " ", "actions": both, "expires_in_secs": 60 }).to_string(), &ana));
    record("no lifetime", send(port, "POST", "/__delegations", &grant(both.clone(), json!(0)), &ana));
    record("beyond the cap", send(port, "POST", "/__delegations", &grant(both.clone(), json!(8 * 3600 + 1)), &ana));
    record("no actions", send(port, "POST", "/__delegations", &grant(json!([]), json!(60)), &ana));
    record("no such mode", send(port, "POST", "/__delegations", &grant(json!([{ "action": "pin_card", "mode": "always" }]), json!(60)), &ana));
    record("not offered", send(port, "POST", "/__delegations", &grant(json!([{ "action": "hide_card", "mode": "confirm" }]), json!(60)), &ana));
    record("beyond the source", send(port, "POST", "/__delegations", &grant(json!([{ "action": "tag_card", "mode": "allow" }]), json!(60)), &ana));
    record("beyond the person", send(port, "POST", "/__delegations", &grant(pin.clone(), json!(60)), &carol));
    record("nobody signed in", send(port, "POST", "/__delegations", &grant(pin.clone(), json!(60)), &[]));
    record("no CSRF token", send(port, "POST", "/__delegations", &grant(pin, json!(60)), &without_csrf(&ana)));

    // The person's grants, and nobody else's.
    record("ana's list", send(port, "GET", "/__delegations", "", &ana));
    record("carol's list", send(port, "GET", "/__delegations", "", &carol));
    record("list signed out", send(port, "GET", "/__delegations", "", &[]));

    // The assistant calls with the grant this server made.
    let assistant = vec![("Authorization".to_string(), format!("Bearer {token}"))];
    record("assistant calls", send(port, "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant));

    // Revoked only by its person, and then it authorizes nothing.
    record("carol revokes ana's", send(port, "DELETE", &format!("/__delegations/{id}"), "", &carol));
    record("revoke without CSRF", send(port, "DELETE", &format!("/__delegations/{id}"), "", &without_csrf(&ana)));
    record("ana revokes", send(port, "DELETE", &format!("/__delegations/{id}"), "", &ana));
    record("revoked again", send(port, "DELETE", &format!("/__delegations/{id}"), "", &ana));
    record("ana's list after", send(port, "GET", "/__delegations", "", &ana));
    record("assistant after", send(port, "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant));
    seen
}

#[test]
fn both_servers_make_list_and_revoke_a_grant_alike() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let served = {
        let server = serve(dir.path(), &dir.path().join("serve-state"));
        the_calls(server.1, &dir.path().join("serve-state"))
    };
    let built_calls = {
        let server = built(dir.path(), &dir.path().join("built-state"));
        the_calls(server.1, &dir.path().join("built-state"))
    };

    // What `corvid serve` answers is what grants are held to.
    let status = |what: &str| served.iter().find(|(name, _)| name == what).map(|(_, (status, _))| *status);
    for (what, expected) in [
        ("not JSON", 400),
        ("beyond the cap", 400),
        ("not offered", 400),
        ("beyond the source", 400),
        ("beyond the person", 403),
        ("nobody signed in", 401),
        ("no CSRF token", 403),
        ("assistant calls", 200),
        ("carol revokes ana's", 404),
        ("ana revokes", 204),
        ("revoked again", 404),
        ("assistant after", 401),
    ] {
        assert_eq!(status(what), Some(expected), "`corvid serve`, {what}: {served:#?}");
    }
    let after = &served.iter().find(|(name, _)| name == "ana's list after").unwrap().1 .1;
    assert_eq!(after["delegations"][0]["status"], "revoked", "{after}");

    for ((what, served), (_, built)) in served.iter().zip(&built_calls) {
        assert_eq!(served, built, "{what}: `corvid serve` answered {served:?}, the built server {built:?}");
    }
    assert_eq!(served.len(), built_calls.len());
}
