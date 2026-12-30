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
//! A call the source and any grant allow runs at once, alike on both: the
//! action's answer as a tool result, a refused input as a tool error, an
//! `approve` inside it as `approval_required`, and the person's history
//! records each call as their assistant's. A call that waits for the
//! person's confirmation is held, alike on both, and decided only by that
//! person: declined, confirmed and run, refused once its grant is revoked
//! or the person lost the authority, and never decided twice.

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
        reviewer: "approvals.decide"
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

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires permission("board.edit"):
    assistants: allow "Clear a column."
    approve WipeColumn(column)
    return column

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

/// What differs by run (an approval's id and where it is polled, a
/// record's times) masked, so two servers' answers can be compared.
fn mask(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                if matches!(name.as_str(), "approval_id" | "poll" | "delegation" | "confirmation_id" | "confirm" | "decline" | "requested_ms" | "ended_ms" | "at_ms" | "expires_ms" | "created_ms") || (name == "id" && field.is_string()) {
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

/// Take `role` from `actor`. A change of role ends the person's sessions,
/// so they sign in again, with session `n`; the headers their requests then
/// carry.
fn take_role(data: &Path, actor: &str, role: &str, n: u32) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    assert!(auth.revoke_actor_role(actor, role, 2).unwrap(), "{actor} held {role}");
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

/// What one server answered, in order, and what the person's history says
/// of the calls.
struct Seen {
    answers: Vec<(String, (u16, Value))>,
    history: Value,
}

fn the_calls(port: u16, data: &Path) -> Seen {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let carol = serve_support::seed_actor_with(data, "carol", None);
    let mut seen = Vec::new();
    // Each answer is kept masked; the call gives it back as it came.
    let mut send = |what: &str, method: &str, path: &str, body: &str, headers: &[(String, String)]| -> Value {
        let (status, _, answer) = serve_support::request(port, method, path, body, headers).expect("the server answers");
        let mut masked = answer.clone();
        mask(&mut masked);
        seen.push((what.to_string(), (status, masked)));
        answer
    };
    let mut call = |what: &str, body: &str, headers: &[(String, String)]| send(what, "POST", "/mcp", body, headers);
    let held = |answer: &Value| answer["result"]["structuredContent"]["confirmation_id"].as_str().expect("a confirmation").to_string();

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
    let made = json!({ "label": "Desk assistant", "actions": [{ "action": "pin_card", "mode": "allow" }, { "action": "tag_card", "mode": "confirm" }], "expires_in_secs": 3600 }).to_string();
    let (status, _, grant) = serve_support::request(port, "POST", "/__delegations", &made, &ana).expect("the server answers");
    assert_eq!(status, 201, "{grant}");
    let grant_id = grant["id"].as_str().expect("an id").to_string();
    let assistant = vec![("Authorization".to_string(), format!("Bearer {}", grant["token"].as_str().expect("a token")))];
    call("the grant's tools", &rpc("tools/list", json!({})), &assistant);
    call("beyond the grant", &rpc("tools/call", json!({ "name": "count_cards", "arguments": { "column": "todo" } })), &assistant);
    let unknown = vec![("Authorization".to_string(), "Bearer cdg_not-a-grant".to_string())];
    call("no such grant", &rpc("tools/list", json!({})), &unknown);

    // Run at once where the source and any grant allow it.
    call("ana's assistant pins", &rpc("tools/call", json!({ "name": "pin_card", "arguments": { "card": 7 }, "_meta": { "reason": "Card 7 is due today." } })), &ana);
    call("ana's assistant counts", &rpc("tools/call", json!({ "name": "count_cards", "arguments": { "column": "todo" } })), &ana);
    call("a refused input", &rpc("tools/call", json!({ "name": "count_cards", "arguments": { "column": 5 } })), &ana);
    call("no arguments", &rpc("tools/call", json!({ "name": "count_cards" })), &ana);
    // A call that says two things: in its arguments, which are the
    // action's input, and in the call itself.
    call("an argument given twice", r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"count_cards","arguments":{"column":"todo","column":"done"}}}"#, &ana);
    call("an argument given twice to a tool ana may not call", r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"hide_card","arguments":{"card":7,"card":8}}}"#, &ana);
    call("two tools named", r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"count_cards","name":"pin_card","arguments":{"card":7}}}"#, &ana);
    call("two ids", r#"{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}"#, &ana);
    call("an approval inside", &rpc("tools/call", json!({ "name": "wipe_column", "arguments": { "column": 2 } })), &ana);
    call("the grant's assistant pins", &rpc("tools/call", json!({ "name": "pin_card", "arguments": { "card": 8 } })), &assistant);
    call("a call without CSRF", &rpc("tools/call", json!({ "name": "pin_card", "arguments": { "card": 7 } })), &without_csrf(&ana));

    // Held for the person where either says `confirm`.
    let tag = |card: Value| rpc("tools/call", json!({ "name": "tag_card", "arguments": { "card": card, "tag": "urgent" }, "_meta": { "reason": "It blocks the release." } }));
    let first = held(&call("ana's assistant asks", &tag(json!(7)), &ana));
    let second = held(&call("ana's assistant asks again", &tag(json!(8)), &ana));
    let granted = held(&call("the grant's assistant asks", &tag(json!(9)), &assistant));
    let unheld = held(&call("asked before a role is lost", &tag(json!(10)), &ana));
    call("a held call's refused input", &tag(json!("seven")), &ana);
    drop(call);
    send("the grant calls the action itself", "POST", "/actions/tag_card", r#"{"card":7,"tag":"urgent"}"#, &assistant);

    // Decided by that person alone, once.
    let confirm = |id: &str| format!("/__confirmations/{id}/confirm");
    let decline = |id: &str| format!("/__confirmations/{id}/decline");
    send("carol confirms ana's", "POST", &confirm(&first), "", &carol);
    send("nobody signed in confirms", "POST", &confirm(&first), "", &[]);
    send("confirmed without CSRF", "POST", &confirm(&first), "", &without_csrf(&ana));
    send("no such confirmation", "POST", &confirm("not-one"), "", &ana);
    send("ana confirms", "POST", &confirm(&first), "", &ana);
    send("ana confirms again", "POST", &confirm(&first), "", &ana);
    send("ana declines", "POST", &decline(&second), "", &ana);
    send("ana declines again", "POST", &decline(&second), "", &ana);
    let (status, _, _) = serve_support::request(port, "DELETE", &format!("/__delegations/{grant_id}"), "", &ana).expect("the server answers");
    assert_eq!(status, 204);
    send("confirmed once the grant is revoked", "POST", &confirm(&granted), "", &ana);
    let ana = take_role(data, "ana", "editor", 2);
    send("confirmed once the role is lost", "POST", &confirm(&unheld), "", &ana);

    let (status_seen, _, mut history) = serve_support::request(port, "GET", "/__activity", "", &ana).expect("the server answers");
    assert_eq!(status_seen, 200, "{history}");
    mask(&mut history);
    Seen { answers: seen, history }
}

/// What the history says of each call: the action, who asked, whether the
/// person confirmed it, and how it ended, newest first.
fn what_was_recorded(history: &Value) -> Vec<Value> {
    history["activity"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| {
            json!({
                "action": entry["action"],
                "requested_by": entry["requested_by"],
                "confirmation": entry["confirmation"]["status"],
                "execution": entry["execution"],
                "approval": entry["approval"]["status"],
                "cost_usd": entry["cost_usd"],
                "unknown_cost_calls": entry["unknown_cost_calls"],
                "assistant_said": entry["assistant_said"],
            })
        })
        .collect()
}

#[test]
fn both_servers_answer_an_assistant_alike() {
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
    assert_eq!(listed(&answer("ana's tools").1), ["pin_card", "tag_card", "count_cards", "wipe_column"], "{:#?}", served.answers);
    assert_eq!(listed(&answer("carol's tools").1), ["count_cards"], "{:#?}", served.answers);
    assert_eq!(listed(&answer("the grant's tools").1), ["pin_card", "tag_card"], "{:#?}", served.answers);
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

    let structured = |what: &str| answer(what).1["result"]["structuredContent"].clone();
    assert_eq!(structured("ana's assistant pins"), json!({ "status": "done", "result": "ana pinned it" }));
    assert_eq!(structured("ana's assistant counts"), json!({ "status": "done", "result": 3 }));
    assert_eq!(structured("the grant's assistant pins"), json!({ "status": "done", "result": "ana pinned it" }));
    assert_eq!(answer("a refused input").1["result"]["isError"], json!(true), "{:#?}", served.answers);
    // The arguments are refused as `POST /actions/<name>` refuses the same
    // input, once the caller is known to be offered the action; the call
    // itself is refused before anything in it is believed.
    let twice = answer("an argument given twice").1["result"].clone();
    assert_eq!(twice["isError"], json!(true), "{twice}");
    assert_eq!(twice["content"][0]["text"], "`column`: Give one value here.", "{twice}");
    assert_eq!(twice["structuredContent"]["refused"][0]["path"], "column", "{twice}");
    assert_eq!(answer("an argument given twice to a tool ana may not call"), answer("not offered"));
    assert_eq!(answer("two tools named").1, json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32600, "message": "`params.name`: Give one value here." } }));
    assert_eq!(answer("two ids").1, json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32600, "message": "`id`: Give one value here." } }));
    assert_eq!(structured("an approval inside")["status"], "approval_required", "{:#?}", served.answers);
    assert_eq!(answer("a call without CSRF").0, 403, "{:#?}", served.answers);

    // Held, and decided by the person alone, once.
    assert_eq!(structured("ana's assistant asks")["status"], "confirmation_required", "{:#?}", served.answers);
    assert_eq!(structured("the grant's assistant asks")["status"], "confirmation_required", "{:#?}", served.answers);
    assert_eq!(answer("a held call's refused input").1["result"]["isError"], json!(true), "{:#?}", served.answers);
    assert_eq!(answer("the grant calls the action itself").1["error"], "confirmation_required", "{:#?}", served.answers);
    for (what, status) in [
        ("carol confirms ana's", 403),
        ("nobody signed in confirms", 401),
        ("confirmed without CSRF", 403),
        ("no such confirmation", 404),
        ("ana confirms", 200),
        ("ana confirms again", 404),
        ("ana declines", 200),
        ("ana declines again", 404),
        ("confirmed once the grant is revoked", 404),
        ("confirmed once the role is lost", 403),
    ] {
        assert_eq!(answer(what).0, status, "`corvid serve`, {what}: {:#?}", served.answers);
    }
    assert_eq!(answer("ana confirms").1, json!(7), "the confirmed call runs: {:#?}", served.answers);

    for ((what, served), (_, built)) in served.answers.iter().zip(&built_seen.answers) {
        assert_eq!(served, built, "{what}: `corvid serve` answered {served:?}, the built server {built:?}");
    }
    assert_eq!(served.answers.len(), built_seen.answers.len());

    // The person's history says the same of every call on both.
    let recorded = what_was_recorded(&served.history);
    assert!(recorded.iter().any(|entry| entry["requested_by"]["kind"] == "assistant" && entry["action"] == "pin_card"), "{recorded:#?}");
    assert!(recorded.iter().any(|entry| entry["confirmation"] == "confirmed" && entry["execution"]["status"] == "succeeded"), "{recorded:#?}");
    assert!(recorded.iter().any(|entry| entry["confirmation"] == "declined"), "{recorded:#?}");
    assert!(recorded.iter().any(|entry| entry["action"] == "pin_card" && entry["assistant_said"] == "Card 7 is due today."), "{recorded:#?}");
    assert!(recorded.iter().any(|entry| entry["confirmation"] == "confirmed" && entry["assistant_said"] == "It blocks the release." && entry["cost_usd"].as_f64() == Some(0.0)), "{recorded:#?}");
    assert_eq!(recorded, what_was_recorded(&built_seen.history));
}
