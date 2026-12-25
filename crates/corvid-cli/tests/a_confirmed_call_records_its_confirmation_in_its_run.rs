//! When a person confirms a call their assistant asked for, the
//! confirmation is recorded in the run of the call it confirmed, on both
//! servers. A built server records it inside the call's run, just before
//! the call's `action` event (`corvid_action_begin`); `corvid serve` used to
//! record it on the server's own runtime, outside every run, so the
//! confirmed call's run did not say it had been confirmed.
//!
//! The held call is a run too, holding its request and that it was
//! proposed to the person: a built server records it so; `corvid serve`
//! used to record the proposal outside every run and the held call as no
//! run at all.
//!
//! The same assistant call is held and then confirmed on both servers. The
//! answers match, and both servers record the same two runs.

mod serve_support;

use corvid_trace_schema::{read_events_from_path, TraceEvent};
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

action tag_card(card: Int, tag: String) -> Int requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return card

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours
"#;

/// A server and its port, stopped when dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `command` given a data directory, the CSRF secret, a sign-in provider
/// and somewhere to write its traces.
fn settings<'a>(command: &'a mut Command, data: &Path, traces: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_TEST_TRACE_DIR", traces)
}

/// The assistant asks to tag card 7, and the person confirms it. What each
/// was answered (status, body, and whether the answer named its run), and
/// the held call's id.
fn ask_and_confirm(port: u16, ana: &[(String, String)]) -> (Vec<(u16, Value, bool)>, String) {
    let ask = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "tag_card", "arguments": { "card": 7, "tag": "urgent" } },
    })
    .to_string();
    let (status, asked_headers, asked) = serve_support::request(port, "POST", "/mcp", &ask, ana).expect("the server answers");
    let id = asked["result"]["structuredContent"]["confirmation_id"].as_str().unwrap_or_else(|| panic!("the call is held: {asked}")).to_string();
    let mut held = asked.clone();
    // The held call's id and the paths that name it differ by server.
    for field in ["confirmation_id", "confirm", "decline", "expires_ms"] {
        if let Some(value) = held["result"]["structuredContent"].get_mut(field) {
            *value = json!("<varies>");
        }
    }
    let (confirmed_status, confirmed_headers, confirmed) =
        serve_support::request(port, "POST", &format!("/__confirmations/{id}/confirm"), "", ana).expect("the server answers");
    let names_its_run = |headers: &[(String, String)]| headers.iter().any(|(header, value)| header == "corvid-run" && !value.is_empty());
    (vec![(status, held, names_its_run(&asked_headers)), (confirmed_status, confirmed, names_its_run(&confirmed_headers))], id)
}

/// Each run in `traces`: its host events, by name and payload, with the
/// held call's `id` and the activity entry masked. Sorted, so two servers'
/// runs compare whatever order their files are listed in.
fn runs(traces: &Path, id: &str) -> Vec<Vec<(String, Value)>> {
    let mut runs: Vec<_> = std::fs::read_dir(traces)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .map(|path| {
            let events = read_events_from_path(&path).unwrap_or_else(|error| panic!("{} does not read as a trace: {error}", path.display()));
            events
                .iter()
                .filter_map(|event| match event {
                    TraceEvent::HostEvent { name, payload, .. } => {
                        let mut payload = payload.clone();
                        if payload["confirmation"] == id {
                            payload["confirmation"] = json!("<the held call>");
                        }
                        if payload.get("activity").is_some() {
                            payload["activity"] = json!("<its entry>");
                        }
                        Some((name.clone(), payload))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .filter(|events| !events.is_empty())
        .collect();
    runs.sort_by_key(|run| format!("{run:?}"));
    runs
}

#[test]
fn a_confirmed_call_records_its_confirmation_in_its_run_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    std::fs::create_dir_all(&serve_data).unwrap();
    std::fs::create_dir_all(&built_data).unwrap();
    let serve_ana = serve_support::seed_actor(&serve_data, "ana", "editor");
    let built_ana = serve_support::seed_actor(&built_data, "ana", "editor");
    let (serve_traces, built_traces) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &serve_data, serve_traces.path()));
    let serve = Running(child, port);
    let (from_serve, serve_id) = ask_and_confirm(serve.1, &serve_ana);
    drop(serve);
    let mut command = serve_support::built_server(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &built_data, built_traces.path()));
    let server = Running(child, port);
    let (from_built, built_id) = ask_and_confirm(server.1, &built_ana);
    drop(server);

    assert_eq!((from_serve[1].0, &from_serve[1].1), (200, &json!(7)), "corvid serve runs the confirmed call: {from_serve:?}");
    assert!(from_serve.iter().all(|(_, _, names_its_run)| *names_its_run), "corvid serve names the run in each answer: {from_serve:?}");
    // A built server answers alike, but its answer to the held call names no
    // run yet (built half open): its runner answers `/mcp` itself.
    let mut from_serve_as_built_names_runs = from_serve.clone();
    from_serve_as_built_names_runs[0].2 = false;
    assert_eq!(
        from_built, from_serve_as_built_names_runs,
        "the built server answers the assistant and the person as corvid serve does; \
         if its held answer now names its run, compare the answers whole"
    );

    // Two runs on each server. The held call: its request, and that it was
    // proposed to the person. The confirmed call: its request, the person's
    // confirmation, then the call itself.
    let request = ("route.request".to_string(), json!({ "method": "POST", "route": "/actions/tag_card" }));
    let confirmation = |status: &str| {
        ("assistant.confirmation".to_string(), json!({ "confirmation": "<the held call>", "action": "tag_card", "actor": "ana", "status": status }))
    };
    let held_run = vec![request.clone(), confirmation("proposed")];
    let confirmed_run = vec![
        request,
        confirmation("confirmed"),
        (
            "action".to_string(),
            json!({ "action": "tag_card", "actor": "ana", "tenant": "public", "surface": "assistant", "confirmation": "<the held call>", "activity": "<its entry>" }),
        ),
    ];
    let mut expected = vec![held_run, confirmed_run];
    expected.sort_by_key(|run| format!("{run:?}"));
    let from_serve_runs = runs(serve_traces.path(), &serve_id);
    assert_eq!(
        from_serve_runs, expected,
        "corvid serve records the held call and the confirmed call as runs, each holding its own confirmation event"
    );
    assert_eq!(runs(built_traces.path(), &built_id), from_serve_runs, "the built server records every run as corvid serve does");
}
