//! An assistant's action shows its cost and its reason, through a real
//! `corvid serve` (docs/proposals/an-assistants-reason-is-shown.md): the
//! person's record of a call an assistant made through `/mcp` says what the
//! run spent on models, from the run's own usage records, and what the
//! assistant said about it, in its own words, sent in the call's
//! `_meta.reason`. A call without a reason says nothing of one; a long
//! reason is cut to the cap; and the page sets the words as text.

mod serve_support;

use serde_json::{json, Value};
use serve_support::CSRF_SECRET;
use std::path::Path;
use std::process::{Child, Command};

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
            .arg("serve").arg("--for-tests")
            .arg(dir.join("main.cor"))
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_MODEL", "priced")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_RESPONSE", "\"A short summary.\"")
            .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000")
            .current_dir(dir),
    );
    Served { child, port }
}

fn call(served: &Served, method: &str, path: &str, body: Value, headers: &[(String, String)]) -> (u16, Value) {
    serve_support::request(served.port, method, path, &body.to_string(), headers)
        .map(|(status, _, body)| (status, body))
        .expect("the request completes")
}

fn tool_call(name: &str, arguments: Value, meta: Option<Value>) -> Value {
    let mut params = json!({ "name": name, "arguments": arguments });
    if let Some(meta) = meta {
        params["_meta"] = meta;
    }
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params })
}

fn history(served: &Served, person: &[(String, String)]) -> Vec<Value> {
    let (status, history) = call(served, "GET", "/__activity", json!(null), person);
    assert_eq!(status, 200, "{history}");
    history["activity"].as_array().expect("a list").clone()
}

fn project() -> (tempfile::TempDir, Vec<(String, String)>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    (dir, ana)
}

/// The acceptance case: an assistant runs an action that calls a model, and
/// says why; the person's record shows what the run cost and the words, as
/// the entry and the one entry by its ID give them. A call with no reason
/// says nothing of one, and one that spent nothing says $0.
#[test]
fn an_assistants_call_shows_what_it_cost_and_what_it_said() {
    let (dir, ana) = project();
    let served = start(dir.path());

    let reason = "The person asked for a summary of card 3 before the meeting.";
    let (status, answer) = call(&served, "POST", "/mcp", tool_call("summarize_card", json!({"card": 3}), Some(json!({"reason": reason}))), &ana);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["structuredContent"]["status"], "done", "{answer}");

    let entries = history(&served, &ana);
    let entry = &entries[0];
    assert_eq!(entry["requested_by"]["kind"], "assistant", "{entry}");
    assert_eq!(entry["execution"]["status"], "succeeded", "{entry}");
    assert_eq!(entry["cost_usd"].as_f64(), Some(0.0042), "the run's one model call: {entry}");
    assert!(entry.get("unknown_cost_calls").is_none(), "every call's cost is known: {entry}");
    assert_eq!(entry["assistant_said"], reason, "{entry}");
    let id = entry["id"].as_str().unwrap();
    let (_, one) = call(&served, "GET", &format!("/__activity/{id}"), json!(null), &ana);
    assert_eq!((one["cost_usd"].as_f64(), one["assistant_said"].as_str()), (Some(0.0042), Some(reason)), "{one}");

    // No reason: the entry says nothing of one. A run that called no model
    // says $0, which the page reads as no cost.
    let (_, _) = call(&served, "POST", "/mcp", tool_call("summarize_card", json!({"card": 4}), None), &ana);
    let (status, _) = call(&served, "POST", "/actions/note", json!({"card": 4, "reason": "done"}), &ana);
    assert_eq!(status, 200);
    let entries = history(&served, &ana);
    let (own, silent) = (&entries[0], &entries[1]);
    assert!(silent.get("assistant_said").is_none(), "no reason, nothing said: {silent}");
    assert_eq!(silent["cost_usd"].as_f64(), Some(0.0042), "{silent}");
    assert_eq!(own["requested_by"]["kind"], "person");
    assert_eq!(own["cost_usd"].as_f64(), Some(0.0), "{own}");
    assert!(own.get("assistant_said").is_none(), "{own}");
}

/// A held call keeps the reason from when it was asked, and an action's
/// own input named `reason` stays its input: the two never mix. A long
/// reason is cut to the cap, and its markup is kept as text, for the page
/// to show as text.
#[test]
fn a_held_calls_reason_is_capped_kept_apart_from_its_inputs_and_shown_as_text() {
    let (dir, ana) = project();
    let served = start(dir.path());

    let long = format!("<b>Moved</b> <script>alert(1)</script> {}", "because ".repeat(100));
    let asked = tool_call("note", json!({"card": 7, "reason": "the input"}), Some(json!({"reason": long})));
    let (_, proposed) = call(&served, "POST", "/mcp", asked, &ana);
    let confirm = proposed["result"]["structuredContent"]["confirm"].as_str().expect("a confirmation is asked for").to_string();
    let waiting = &history(&served, &ana)[0];
    let said = waiting["assistant_said"].as_str().expect("the reason is kept while the call waits");
    assert_eq!(said.chars().count(), corvid_runtime::assistant_answers::MOST_SAID, "{said}");
    assert!(said.ends_with('…') && said.starts_with("<b>Moved</b> <script>"), "kept as the words it sent, cut: {said}");
    assert_eq!(waiting["inputs"], json!({"card": 7, "reason": "the input"}), "the action's own input: {waiting}");
    assert!(waiting.get("cost_usd").is_none(), "nothing has run yet: {waiting}");

    let (status, answer) = call(&served, "POST", &confirm, json!({}), &ana);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer, json!("noted 7: the input"), "the action read its own input");
    let ran = &history(&served, &ana)[0];
    assert_eq!(ran["assistant_said"], json!(said), "the words stay with the call once it runs: {ran}");
    assert_eq!(ran["cost_usd"].as_f64(), Some(0.0), "{ran}");

    // The page labels the words as the assistant's and sets them as text,
    // never as markup; it says the cost in words.
    let (status, script) = call(&served, "GET", "/target/wasm/activity-history.js", json!(null), &ana);
    assert_eq!(status, 200);
    let script = script.as_str().expect("the script's text");
    assert!(script.contains(r#"part("The assistant said", "“" + entry.assistant_said + "”")"#), "labelled and quoted");
    assert!(script.contains("node.textContent = text") && !script.contains("innerHTML"), "every part is set as text");
    assert!(script.contains(r#"return known ?? "No cost""#) && script.contains(r#"part("Cost", cost)"#));
}
