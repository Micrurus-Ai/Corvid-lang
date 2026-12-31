//! A person grants an assistant some of their actions, lists their grants
//! and revokes one, alike on both servers. A program whose `identity`
//! block declares `delegation: up_to` serves `/__delegations` under
//! `corvid serve` and as a built server; the same calls get the same
//! answers from each, every refusal included, and a grant made on the
//! built server is the one its assistant then calls with.
//!
//! On both servers a grant never outlasts its person's authority, a
//! revoked grant is refused on the very next call, and its token is shown
//! once, when it is made: never in a list, a log line or a trace.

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

action pin_card(card: Int, by: Caller) -> String requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    return by.id + " pinned it"

action tag_card(card: Int) -> Int requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return card

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

agent main() -> String:
    return "board"
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Running {
    /// Stop the server, and what it wrote to its log.
    fn stop(mut self) -> String {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let mut said = String::new();
        if let Some(mut pipe) = self.0.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut said);
        }
        said
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Each server keeps its sign-ins in `<data>`, and its traces beside them.
fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .stderr(Stdio::piped())
        .env("CORVID_TEST_TRACE_DIR", data.with_extension("traces"))
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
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

/// What differs by run (a grant's id, its token and its times) masked,
/// so two servers' answers can be compared.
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

/// Every file under `dir`, read as text.
fn all_text(dir: &Path) -> String {
    let mut text = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&all_text(&path));
        } else {
            text.push_str(&String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()));
        }
    }
    text
}

/// Take `role` from `actor`, or give it back. A change of role ends the
/// person's sessions, so they sign in again, with session `n`; the
/// headers their requests then carry.
fn set_role(data: &Path, actor: &str, role: &str, held: bool, n: u32) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    if held {
        auth.grant_actor_role(actor, role, 3).unwrap();
    } else {
        assert!(auth.revoke_actor_role(actor, role, 2).unwrap(), "{actor} held {role}");
    }
    let (token, binding) = (format!("token-{actor}-{n}"), format!("csrf-{actor}-{n}"));
    auth.create_session(SessionCreate {
        id: format!("session-{actor}-{n}"),
        actor_id: actor.into(),
        tenant_id: "public".into(),
        raw_token: token.clone(),
        issued_ms: 4,
        expires_ms: 9_000_000_000_000,
        csrf_binding_id: binding.clone(),
    })
    .unwrap();
    let csrf = mint_csrf_token(&binding, serve_support::CSRF_SECRET.as_bytes()).unwrap();
    vec![("Cookie".to_string(), format!("corvid_session={token}; corvid_csrf={csrf}")), ("X-CSRF-Token".to_string(), csrf)]
}

/// What one server answered, in order, and the token it made.
struct Seen {
    answers: Vec<(String, (u16, Value))>,
    /// Every body exactly as it was sent, the token unmasked.
    raw: Vec<(String, String)>,
    token: String,
}

/// Everything one server answers, in order.
fn the_calls(port: u16, data: &Path) -> Seen {
    std::fs::create_dir_all(data).unwrap();
    let mut ana = serve_support::seed_actor(data, "ana", "editor");
    let carol = serve_support::seed_actor_with(data, "carol", None);
    let both = json!([{ "action": "pin_card", "mode": "allow" }, { "action": "tag_card", "mode": "confirm" }]);
    let pin = json!([{ "action": "pin_card", "mode": "allow" }]);
    let mut seen = Vec::new();
    let mut raw = Vec::new();
    let mut call = |what: &str, method: &str, path: &str, body: &str, headers: &[(String, String)]| {
        let (status, _, mut answer) = serve_support::request(port, method, path, body, headers).expect("the server answers");
        raw.push((what.to_string(), answer.to_string()));
        mask(&mut answer);
        seen.push((what.to_string(), (status, answer)));
    };

    // A grant made, its token shown once.
    let (status, _, made) = serve_support::request(port, "POST", "/__delegations", &grant(both.clone(), json!(3600)), &ana).expect("the server answers");
    assert_eq!(status, 201, "{made}");
    let id = made["id"].as_str().expect("an id").to_string();
    let token = made["token"].as_str().expect("a token").to_string();
    assert!(token.starts_with("cdg_"), "a grant's token says it is one");
    assert_eq!(made["expires_ms"].as_u64().unwrap() - made["issued_ms"].as_u64().unwrap(), 3_600_000, "{made}");
    let mut shown = made.clone();
    mask(&mut shown);
    let mut seen_made = Some(("made".to_string(), (status, shown)));

    // Each refusal of a grant that cannot be made.
    call("not JSON", "POST", "/__delegations", "{", &ana);
    call("a mode given twice", "POST", "/__delegations", r#"{"label":"Desk","actions":[{"action":"tag_card","mode":"confirm","mode":"allow"}],"expires_in_secs":60}"#, &ana);
    call("no label", "POST", "/__delegations", &json!({ "label": " ", "actions": both, "expires_in_secs": 60 }).to_string(), &ana);
    call("no lifetime", "POST", "/__delegations", &grant(both.clone(), json!(0)), &ana);
    call("beyond the cap", "POST", "/__delegations", &grant(both.clone(), json!(8 * 3600 + 1)), &ana);
    call("no actions", "POST", "/__delegations", &grant(json!([]), json!(60)), &ana);
    call("no such mode", "POST", "/__delegations", &grant(json!([{ "action": "pin_card", "mode": "always" }]), json!(60)), &ana);
    call("not offered", "POST", "/__delegations", &grant(json!([{ "action": "hide_card", "mode": "confirm" }]), json!(60)), &ana);
    call("beyond the source", "POST", "/__delegations", &grant(json!([{ "action": "tag_card", "mode": "allow" }]), json!(60)), &ana);
    call("beyond the person", "POST", "/__delegations", &grant(pin.clone(), json!(60)), &carol);
    call("nobody signed in", "POST", "/__delegations", &grant(pin.clone(), json!(60)), &[]);
    call("no CSRF token", "POST", "/__delegations", &grant(pin, json!(60)), &without_csrf(&ana));

    // The person's grants, and nobody else's.
    call("ana's list", "GET", "/__delegations", "", &ana);
    call("carol's list", "GET", "/__delegations", "", &carol);
    call("list signed out", "GET", "/__delegations", "", &[]);

    // The assistant calls with the grant this server made.
    let assistant = vec![("Authorization".to_string(), format!("Bearer {token}"))];
    call("assistant calls", "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);

    // A grant never outlasts its person's authority: without the role, the
    // assistant is refused, and the person cannot grant the action anew.
    ana = set_role(data, "ana", "editor", false, 2);
    call("assistant without ana's authority", "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);
    call("ana grants without authority", "POST", "/__delegations", &grant(json!([{ "action": "pin_card", "mode": "allow" }]), json!(60)), &ana);
    ana = set_role(data, "ana", "editor", true, 3);
    call("assistant with it again", "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);

    // Revoked only by its person, and then it authorizes nothing.
    call("carol revokes ana's", "DELETE", &format!("/__delegations/{id}"), "", &carol);
    call("revoke without CSRF", "DELETE", &format!("/__delegations/{id}"), "", &without_csrf(&ana));
    call("ana revokes", "DELETE", &format!("/__delegations/{id}"), "", &ana);
    call("revoked again", "DELETE", &format!("/__delegations/{id}"), "", &ana);
    call("ana's list after", "GET", "/__delegations", "", &ana);
    call("assistant after", "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);
    drop(call);
    let mut answers = vec![seen_made.take().unwrap()];
    answers.extend(seen);
    Seen { answers, raw, token }
}

#[test]
fn both_servers_make_list_and_revoke_a_grant_alike() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    let server = serve(dir.path(), &serve_data);
    let served = the_calls(server.1, &serve_data);
    let serve_said = server.stop();
    let server = built(dir.path(), &built_data);
    let built_seen = the_calls(server.1, &built_data);
    let built_said = server.stop();

    // What `corvid serve` answers is what grants are held to.
    let status = |what: &str| served.answers.iter().find(|(name, _)| name == what).map(|(_, (status, _))| *status);
    for (what, expected) in [
        ("not JSON", 400),
        ("a mode given twice", 400),
        ("beyond the cap", 400),
        ("not offered", 400),
        ("beyond the source", 400),
        ("beyond the person", 403),
        ("nobody signed in", 401),
        ("no CSRF token", 403),
        ("assistant calls", 200),
        ("assistant without ana's authority", 403),
        ("ana grants without authority", 403),
        ("assistant with it again", 200),
        ("carol revokes ana's", 404),
        ("ana revokes", 204),
        ("revoked again", 404),
        ("assistant after", 401),
    ] {
        assert_eq!(status(what), Some(expected), "`corvid serve`, {what}: {:#?}", served.answers);
    }
    let after = &served.answers.iter().find(|(name, _)| name == "ana's list after").unwrap().1 .1;
    assert_eq!(after["delegations"][0]["status"], "revoked", "{after}");

    for ((what, served), (_, built)) in served.answers.iter().zip(&built_seen.answers) {
        assert_eq!(served, built, "{what}: `corvid serve` answered {served:?}, the built server {built:?}");
    }
    assert_eq!(served.answers.len(), built_seen.answers.len());

    // The token is shown once, when the grant is made, and nowhere else.
    for (server, seen, said, data) in [("corvid serve", &served, &serve_said, &serve_data), ("the built server", &built_seen, &built_said, &built_data)] {
        for (what, body) in &seen.raw {
            assert!(!body.contains(&seen.token), "{server} showed the grant's token in its answer to {what}");
        }
        let secret = seen.token.trim_start_matches("cdg_");
        assert!(!said.contains(secret), "{server} wrote the grant's token to its log");
        let traced = all_text(&data.with_extension("traces"));
        assert!(traced.contains("pin_card"), "{server} recorded the assistant's calls, so its traces are read");
        assert!(!traced.contains(secret), "{server} traced the grant's token");
    }
}
