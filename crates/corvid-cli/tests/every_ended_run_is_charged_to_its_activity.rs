//! Every way a served run ends charges its activity entry once with what
//! it spent on models (docs/proposals/an-assistants-reason-is-shown.md):
//! a stream that fails after two items, a stream that completes, a run
//! that fails without streaming and one that answers, each with no model
//! call ($0) and with one ($0.0042).

mod serve_support;

use serde_json::{json, Value};
use serve_support::CSRF_SECRET;
use std::path::Path;
use std::process::{Child, Command};

/// Every model call costs $0.0042: a thousand tokens in at $2 a million and
/// a thousand out at $2.20.
const APP: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

model priced:
    input_cost_per_million: $2
    output_cost_per_million: $2.20

prompt summarize(card: Int) -> String:
    "Summarize card {card}."

action fail_after_two(zero: Int) -> Stream<Int> requires authenticated:
    yield 1
    yield 2
    yield 10 / zero

action ask_then_fail_after_two(zero: Int) -> Stream<String> requires authenticated:
    yield summarize(1)
    yield "two"
    yield (10 / zero).to_string()

action count_two(zero: Int) -> Stream<Int> requires authenticated:
    yield 1
    yield 2

action divide(zero: Int) -> Int requires authenticated:
    return 10 / zero

action ask_then_divide(zero: Int) -> Int requires authenticated:
    said = summarize(1)
    return said.length() / zero

action ask(zero: Int) -> String requires authenticated:
    return summarize(zero)

@approval(role: "reviewer", risk: "summary", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action ask_once_approved(card: Int) -> String requires authenticated:
    approve Summarize(card)
    return summarize(card)

@approval(role: "reviewer", risk: "summary", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action ask_then_wait(card: Int) -> String requires authenticated:
    said = summarize(card)
    approve Send(card)
    return said

traces: none
"#;

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(dir: &Path) -> (Served, u16) {
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.arg("serve").arg("--for-tests").arg(dir.join("main.cor")).arg("--listen").arg("127.0.0.1:0");
    start_with(serve, dir)
}

/// The app in `dir` built with `corvid build --target=server`, started.
fn start_built(dir: &Path) -> (Served, u16) {
    start_with(serve_support::built_server(dir), dir)
}

/// Start `server` on the app in `dir`, with its data, sign-in and the
/// priced stand-in model.
fn start_with(mut server: Command, dir: &Path) -> (Served, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(
        server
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
    (Served(child), port)
}

#[test]
fn every_way_a_served_run_ends_charges_its_entry_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let (_served, port) = start(dir.path());

    // Each action, how its run ends, and what it spent.
    let cases = [
        ("fail_after_two", "failed", 0.0),
        ("ask_then_fail_after_two", "failed", 0.0042),
        ("count_two", "succeeded", 0.0),
        ("divide", "failed", 0.0),
        ("ask_then_divide", "failed", 0.0042),
        ("ask", "succeeded", 0.0042),
    ];
    for (action, ..) in cases {
        serve_support::request(port, "POST", &format!("/actions/{action}"), r#"{"zero": 0}"#, &ana).expect("the server answers");
    }
    let (status, _, feed) = serve_support::request(port, "GET", "/__activity", "", &ana).expect("the server answers");
    assert_eq!(status, 200, "{feed}");
    let entries = feed["activity"].as_array().expect("a list");
    assert_eq!(entries.len(), cases.len(), "{feed}");
    for (action, ended, cost) in cases {
        let entry: &Value = entries.iter().find(|entry| entry["action"] == action).unwrap_or_else(|| panic!("{action}: {feed}"));
        assert_eq!(entry["execution"]["status"], json!(ended), "{action}: {entry}");
        assert_eq!(entry["cost_usd"].as_f64(), Some(cost), "{action} is charged what it spent, once: {entry}");
    }
}

/// A run a reviewer's approval releases is charged to the entry of the call
/// it held, so the entry says what the request spent across its runs: a
/// model call after the `approve` is charged when the approved run makes it;
/// one before it is charged once, by the run that made it, since the
/// approved run serves it from the request's record; a denied request is
/// charged only what its first run spent. Before, an approved run was never
/// charged, and an entry whose model call came after its `approve` read $0
/// (readiness item 363). It holds on `corvid serve` and on a built server,
/// whose approved run is a process of its own that says what it spent.
#[test]
fn a_run_an_approval_releases_is_charged_to_its_entry() {
    for (server, start) in [("corvid serve", start as fn(&Path) -> (Served, u16)), ("a built server", start_built)] {
        an_approved_run_is_charged_to_its_entry(server, start);
    }
}

fn an_approved_run_is_charged_to_its_entry(server: &str, start: fn(&Path) -> (Served, u16)) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let mo = serve_support::seed_actor(&data, "mo", "reviewer");
    let (_served, port) = start(dir.path());
    let ask = |action: &str, card: i64| {
        let (status, _, asked) =
            serve_support::request(port, "POST", &format!("/actions/{action}"), &json!({ "card": card }).to_string(), &ana).expect("the server answers");
        assert_eq!(status, 202, "{action} waits for a reviewer: {asked}");
        asked["approval_id"].as_str().unwrap_or_else(|| panic!("an approval id in {asked}")).to_string()
    };
    let decide = |id: &str, decision: &str| {
        let (status, _, answer) = serve_support::request(port, "POST", &format!("/__approvals/{id}/{decision}"), "", &mo).expect("the server answers");
        assert_eq!(status, 200, "{decision} {id}: {answer}");
    };

    let after = ask("ask_once_approved", 1);
    decide(&after, "approve");
    let before = ask("ask_then_wait", 2);
    decide(&before, "approve");
    let denied = ask("ask_then_wait", 3);
    decide(&denied, "deny");

    let (status, _, feed) = serve_support::request(port, "GET", "/__activity", "", &ana).expect("the server answers");
    assert_eq!(status, 200, "{feed}");
    let entries = feed["activity"].as_array().expect("a list");
    let entry = |card: i64| -> &Value {
        entries.iter().find(|entry| entry["inputs"]["card"] == json!(card)).unwrap_or_else(|| panic!("card {card}: {feed}"))
    };
    for (card, ended, cost, what) in [
        (1, "succeeded", 0.0042, "the model call after the approval is charged when the approved run makes it"),
        (2, "succeeded", 0.0042, "the model call before the approval is charged once, not again when the approved run reuses it"),
        (3, "refused", 0.0042, "a denied request is charged only what its first run spent"),
    ] {
        let entry = entry(card);
        assert_eq!(entry["execution"]["status"], json!(ended), "{server}, card {card}: {entry}");
        assert_eq!(entry["cost_usd"].as_f64(), Some(cost), "{server}, card {card}: {what}: {entry}");
    }
}
