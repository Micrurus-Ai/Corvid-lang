//! What an assistant's call cost and what the assistant said about it are
//! recorded alike by `corvid serve` and by a built server
//! (docs/proposals/an-assistants-reason-is-shown.md). The same program, the
//! same person and the same calls through `/mcp`, against each server, give
//! the same entries in the person's activity: the run's model cost, exact,
//! from the run's own usage records; the assistant's words from the call's
//! `_meta.reason`, cleaned and capped by the one rule; nothing said where no
//! reason was sent; a held call's reason kept from when it was asked and
//! still there once the person confirms it; and $0 for a run that called no
//! model.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// Every model call costs $0.0042: a thousand tokens in at $2 a million and
/// a thousand out at $2.20. `note` takes an input of its own named
/// `reason`, which stays the action's input and is never the assistant's.
const APP: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

model priced:
    input_cost_per_million: $2
    output_cost_per_million: $2.20

prompt summarize(card: Int) -> String:
    "Summarize card {card}."

action summarize_card(card: Int) -> String requires permission("board.edit"):
    assistants: allow "Summarize a card."
    return summarize(card)

action note(card: Int, reason: String) -> String requires permission("board.edit"):
    assistants: confirm "Note why a card moved."
    return "noted " + card.to_string() + ": " + reason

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

/// Each server keeps its sign-ins and activity in `<data>`, and answers
/// every model call with the same priced mock answer.
fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .stderr(Stdio::null())
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_MODEL", "priced")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "\"A short summary.\"")
        .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000")
}

fn serve(dir: &Path, data: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "--for-tests", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

fn built(dir: &Path, data: &Path) -> Running {
    let mut command = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

fn tool_call(name: &str, arguments: Value, reason: Option<&str>) -> String {
    let mut params = json!({ "name": name, "arguments": arguments });
    if let Some(reason) = reason {
        params["_meta"] = json!({ "reason": reason });
    }
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }).to_string()
}

/// What the person's activity says of each call, newest first, without
/// what differs by run (ids and times).
fn the_entries(port: u16, data: &Path) -> Vec<Value> {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let send = |method: &str, path: &str, body: &str| {
        let (status, _, answer) = serve_support::request(port, method, path, body, &ana).expect("the server answers");
        (status, answer)
    };

    // Allowed, with a reason, and with one that has control and direction
    // characters in it; allowed without one; and the person's own call.
    let (status, answer) = send("POST", "/mcp", &tool_call("summarize_card", json!({ "card": 3 }), Some("The person asked for a summary of card 3.")));
    assert_eq!((status, &answer["result"]["structuredContent"]["status"]), (200, &json!("done")), "{answer}");
    send("POST", "/mcp", &tool_call("summarize_card", json!({ "card": 4 }), Some("Before\u{202E} the\tmeeting.")));
    send("POST", "/mcp", &tool_call("summarize_card", json!({ "card": 5 }), None));
    let (status, _) = send("POST", "/actions/note", r#"{"card": 4, "reason": "done"}"#);
    assert_eq!(status, 200);

    // Held, with a reason past the cap; then confirmed and run.
    let long = format!("<b>Moved</b> {}", "because ".repeat(100));
    let (_, proposed) = send("POST", "/mcp", &tool_call("note", json!({ "card": 7, "reason": "the input" }), Some(&long)));
    let confirm = proposed["result"]["structuredContent"]["confirm"].as_str().expect("a confirmation is asked for").to_string();
    let (status, answer) = send("POST", &confirm, "");
    assert_eq!((status, &answer), (200, &json!("noted 7: the input")));

    let (status, history) = send("GET", "/__activity", "");
    assert_eq!(status, 200, "{history}");
    history["activity"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| {
            json!({
                "action": entry["action"],
                "requested_by": entry["requested_by"]["kind"],
                "inputs": entry["inputs"],
                "execution": entry["execution"]["status"],
                "cost_usd": entry["cost_usd"],
                "unknown_cost_calls": entry["unknown_cost_calls"],
                "assistant_said": entry["assistant_said"],
            })
        })
        .collect()
}

#[test]
fn an_assistants_cost_and_reason_are_recorded_alike_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    let served = {
        let server = serve(dir.path(), &serve_data);
        the_entries(server.1, &serve_data)
    };
    let built_entries = {
        let server = built(dir.path(), &built_data);
        the_entries(server.1, &built_data)
    };

    // What `corvid serve` records is what a built server is held to.
    assert_eq!(served.len(), 5, "{served:#?}");
    assert_eq!(served[0]["action"], "note");
    assert_eq!(served[0]["cost_usd"].as_f64(), Some(0.0), "a run that called no model: {served:#?}");
    let said = served[0]["assistant_said"].as_str().expect("the held call's reason stays once it runs");
    assert_eq!(said.chars().count(), corvid_runtime::assistant_answers::MOST_SAID, "{said}");
    assert!(said.starts_with("<b>Moved</b> because") && said.ends_with('…'), "kept as the words it sent, cut: {said}");
    assert_eq!(served[0]["inputs"], json!({ "card": 7, "reason": "the input" }), "the action's own input: {served:#?}");
    assert_eq!((served[1]["requested_by"].as_str(), served[1]["cost_usd"].as_f64()), (Some("person"), Some(0.0)), "{served:#?}");
    assert_eq!(served[1]["assistant_said"], Value::Null, "{served:#?}");
    assert_eq!((served[2]["cost_usd"].as_f64(), &served[2]["assistant_said"]), (Some(0.0042), &Value::Null), "no reason, nothing said: {served:#?}");
    assert_eq!(served[3]["assistant_said"], "Before  the meeting.", "{served:#?}");
    assert_eq!((served[4]["cost_usd"].as_f64(), served[4]["assistant_said"].as_str()), (Some(0.0042), Some("The person asked for a summary of card 3.")), "{served:#?}");
    assert!(served.iter().all(|entry| entry["unknown_cost_calls"].is_null()), "{served:#?}");

    assert_eq!(served, built_entries, "`corvid serve` recorded {served:#?}, the built server {built_entries:#?}");
}
