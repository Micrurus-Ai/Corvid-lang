//! An assistant reaches a program's offered actions at `POST /mcp`, alike
//! on both servers. The same session and the same grant get the same
//! answers from `corvid serve` and from the built server: `initialize`,
//! `ping`, a notification, `tools/list`, an unknown method or tool, and
//! every refusal of the caller.
//!
//! What is listed is what the person may call now: an action whose
//! `requires` they do not meet is not shown, and is answered as an unknown
//! tool, so the answer never says it exists. Through a grant, only what the
//! grant names is listed.
//!
//! A built server lists the tools but does not run them yet: a call to a
//! listed tool is refused by name there, where `corvid serve` runs it.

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

action tag_card(card: Int, tag: String) -> Int requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return card

action count_cards(column: String) -> Int requires authenticated:
    assistants: allow "Count the cards in a column."
    return 3

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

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

/// Each server keeps its sign-ins in `<data>`.
fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .stderr(Stdio::null())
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

/// The person's headers without the CSRF token a change must carry.
fn without_csrf(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers.iter().filter(|(name, _)| !name.eq_ignore_ascii_case("x-csrf-token")).cloned().collect()
}

fn rpc(method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string()
}

/// The names `tools/list` answered with.
fn listed(answer: &Value) -> Vec<&str> {
    answer["result"]["tools"].as_array().map(|tools| tools.iter().filter_map(|tool| tool["name"].as_str()).collect()).unwrap_or_default()
}

/// What one server answered, in order, and what it answered a call to a
/// tool it listed, which the two servers answer differently for now.
struct Seen {
    answers: Vec<(String, (u16, Value))>,
    call: (u16, Value),
}

fn the_calls(port: u16, data: &Path) -> Seen {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let carol = serve_support::seed_actor_with(data, "carol", None);
    let mut seen = Vec::new();
    let mut call = |what: &str, body: &str, headers: &[(String, String)]| {
        let (status, _, answer) = serve_support::request(port, "POST", "/mcp", body, headers).expect("the server answers");
        seen.push((what.to_string(), (status, answer)));
    };

    call("initialize", &rpc("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "desk", "version": "1" } })), &ana);
    call("initialized", &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(), &ana);
    call("ping", &rpc("ping", json!({})), &ana);
    call("ana's tools", &rpc("tools/list", json!({})), &ana);
    call("carol's tools", &rpc("tools/list", json!({})), &carol);
    call("signed out", &rpc("tools/list", json!({})), &[]);
    call("no CSRF token", &rpc("tools/list", json!({})), &without_csrf(&ana));
    call("not JSON", "{", &ana);
    call("no such method", &rpc("resources/list", json!({})), &ana);
    call("not offered", &rpc("tools/call", json!({ "name": "hide_card", "arguments": { "card": 7 } })), &ana);
    call("beyond carol", &rpc("tools/call", json!({ "name": "pin_card", "arguments": { "card": 7 } })), &carol);
    call("no such tool", &rpc("tools/call", json!({ "name": "burn_board", "arguments": {} })), &ana);

    // Through a grant, what the grant names.
    let made = json!({ "label": "Desk assistant", "actions": [{ "action": "pin_card", "mode": "allow" }], "expires_in_secs": 3600 }).to_string();
    let (status, _, grant) = serve_support::request(port, "POST", "/__delegations", &made, &ana).expect("the server answers");
    assert_eq!(status, 201, "{grant}");
    let assistant = vec![("Authorization".to_string(), format!("Bearer {}", grant["token"].as_str().expect("a token")))];
    call("the grant's tools", &rpc("tools/list", json!({})), &assistant);
    call("beyond the grant", &rpc("tools/call", json!({ "name": "count_cards", "arguments": { "column": "todo" } })), &assistant);
    let unknown = vec![("Authorization".to_string(), "Bearer cdg_not-a-grant".to_string())];
    call("no such grant", &rpc("tools/list", json!({})), &unknown);
    drop(call);

    let (status, _, answer) =
        serve_support::request(port, "POST", "/mcp", &rpc("tools/call", json!({ "name": "count_cards", "arguments": { "column": "todo" } })), &ana).expect("the server answers");
    Seen { answers: seen, call: (status, answer) }
}

#[test]
fn both_servers_list_an_assistants_tools_alike() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    let served = {
        let server = serve(dir.path(), &serve_data);
        the_calls(server.1, &serve_data)
    };
    let built_seen = {
        let server = built(dir.path(), &built_data);
        the_calls(server.1, &built_data)
    };

    // What `corvid serve` answers is what a built server is held to.
    let answer = |what: &str| &served.answers.iter().find(|(name, _)| name == what).unwrap().1;
    assert_eq!(listed(&answer("ana's tools").1), ["pin_card", "tag_card", "count_cards"], "{:#?}", served.answers);
    assert_eq!(listed(&answer("carol's tools").1), ["count_cards"], "{:#?}", served.answers);
    assert_eq!(listed(&answer("the grant's tools").1), ["pin_card"], "{:#?}", served.answers);
    assert_eq!(answer("initialized").0, 202);
    assert_eq!(answer("signed out").0, 401);
    assert_eq!(answer("no CSRF token").0, 403);
    assert_eq!(answer("no such grant").0, 401);
    // An action the caller may not call is answered as one that does not exist.
    let unknown = |what: &str| answer(what).1["error"]["code"].clone();
    assert_eq!(unknown("not offered"), json!(-32602));
    assert_eq!(unknown("beyond carol"), unknown("no such tool"));
    assert_eq!(unknown("beyond the grant"), unknown("no such tool"));
    let tool = &answer("ana's tools").1["result"]["tools"][1];
    assert_eq!(tool["description"], "Tag a card.");
    assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");

    for ((what, served), (_, built)) in served.answers.iter().zip(&built_seen.answers) {
        assert_eq!(served, built, "{what}: `corvid serve` answered {served:?}, the built server {built:?}");
    }
    assert_eq!(served.answers.len(), built_seen.answers.len());

    // A call to a listed tool runs under `corvid serve`, and is refused by
    // name on a built server until it runs there too.
    assert_eq!(served.call.0, 200, "{:?}", served.call);
    assert_eq!(served.call.1["result"]["structuredContent"]["result"], json!(3), "{:?}", served.call);
    assert_eq!(built_seen.call.0, 501, "{:?}", built_seen.call);
    assert_eq!(built_seen.call.1["error"], "assistant_calls_not_built", "{:?}", built_seen.call);
}
