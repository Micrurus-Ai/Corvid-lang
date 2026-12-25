//! When a call an assistant asked for is ended without running (the
//! person declines it, it is found past its time, or the person revokes the
//! grant it was asked under), the request that ended it is a run, holding
//! why, on both servers.
//!
//! A built server decides each in a runner of its own, which records the
//! `assistant.confirmation` event (`declined`, `expired`, `revoked`) in that
//! runner's run; a grant made or revoked is recorded the same way, with its
//! `delegation` event. `corvid serve` used to record all of these on the
//! server's own runtime, outside every run, so no run said a call had been
//! declined. The held call's own run ended when its answer named it, so the
//! decision is recorded where it was made, as a confirmed call's
//! confirmation is recorded in the run of the request that confirmed it.
//!
//! The same three calls are held and ended on both servers. The answers
//! match, and both servers record the same runs, but for the differences
//! listed by name below, still open on a built server.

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
    delegation: up_to 8 hours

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

/// The assistant, acting as `caller`, asks to tag `card`; the held call's id.
fn ask(port: u16, caller: &[(String, String)], card: i64) -> String {
    let ask = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "tag_card", "arguments": { "card": card, "tag": "urgent" } },
    })
    .to_string();
    let (_, _, asked) = serve_support::request(port, "POST", "/mcp", &ask, caller).expect("the server answers");
    asked["result"]["structuredContent"]["confirmation_id"].as_str().unwrap_or_else(|| panic!("the call is held: {asked}")).to_string()
}

/// One answer: its status, its body, and whether it named its run.
type Answered = (u16, Value, bool);

fn answered(port: u16, method: &str, path: &str, body: &str, caller: &[(String, String)]) -> Answered {
    let (status, headers, body) = serve_support::request(port, method, path, body, caller).expect("the server answers");
    (status, body, headers.iter().any(|(header, value)| header == "corvid-run" && !value.is_empty()))
}

/// Make the held call `id`'s time already past, in the store both servers
/// keep it in, as fifteen minutes going by would.
fn let_it_expire(data: &Path, id: &str) {
    let store = corvid_runtime::activity::ActivityStore::open(data.join("activity.sqlite")).unwrap();
    let mut waiting = store.waiting_confirmation(id).unwrap().expect("the call waits");
    assert!(store.end_confirmation(id).unwrap());
    waiting.expires_ms = 1;
    store.hold_confirmation(&waiting).unwrap();
}

/// On the server at `port`: a call held and declined, one held and
/// confirmed too late, and a grant made, a call held under it, and the
/// grant revoked. What each ending request was answered, and each id with
/// the name it is masked by.
fn end_three_calls(port: u16, data: &Path, ana: &[(String, String)]) -> (Vec<Answered>, Vec<(String, &'static str)>) {
    let declined = ask(port, ana, 1);
    let mut answers = vec![answered(port, "POST", &format!("/__confirmations/{declined}/decline"), "", ana)];

    let late = ask(port, ana, 2);
    let_it_expire(data, &late);
    answers.push(answered(port, "POST", &format!("/__confirmations/{late}/confirm"), "", ana));

    let grant = json!({ "label": "Desk assistant", "actions": [{ "action": "tag_card", "mode": "confirm" }], "expires_in_secs": 600 }).to_string();
    let (status, _, made) = serve_support::request(port, "POST", "/__delegations", &grant, ana).expect("the server answers");
    assert_eq!(status, 201, "the grant is made: {made}");
    let grant_id = made["id"].as_str().unwrap().to_string();
    let bearer = vec![("Authorization".to_string(), format!("Bearer {}", made["token"].as_str().unwrap()))];
    let revoked = ask(port, &bearer, 3);
    answers.push(answered(port, "DELETE", &format!("/__delegations/{grant_id}"), "", ana));

    let ids = vec![(declined, "<the declined call>"), (late, "<the expired call>"), (revoked, "<the revoked call>"), (grant_id, "<the grant>")];
    (answers, ids)
}

/// Each run in `traces`: its host events, by name and payload, with the ids
/// and the grant's end time masked. Sorted, so two servers' runs compare
/// whatever order their files are listed in.
fn runs(traces: &Path, ids: &[(String, &str)]) -> Vec<Vec<(String, Value)>> {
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
                        for field in ["confirmation", "delegation"] {
                            if let Some((_, masked)) = ids.iter().find(|(id, _)| payload[field] == json!(id)) {
                                payload[field] = json!(masked);
                            }
                        }
                        if payload.get("expires_ms").is_some() {
                            payload["expires_ms"] = json!("<varies>");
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

fn sorted(mut runs: Vec<Vec<(String, Value)>>) -> Vec<Vec<(String, Value)>> {
    runs.sort_by_key(|run| format!("{run:?}"));
    runs
}

/// The routes whose runs a built server records without their
/// `route.request`, and whose answers do not name their run yet: its runner
/// for a decision or a grant records the event, but not the request it
/// answers (built half open). Remove a route once a built server records it.
const BUILT_RUNS_WITHOUT_THEIR_REQUEST: [&str; 4] =
    ["/__confirmations/{id}/decline", "/__confirmations/{id}/confirm", "/__delegations", "/__delegations/{id}"];

#[test]
fn a_call_ended_without_running_records_why_in_its_run_on_both_servers() {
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
    let (from_serve, serve_ids) = end_three_calls(serve.1, &serve_data, &serve_ana);
    drop(serve);
    let mut command = serve_support::built_server(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &built_data, built_traces.path()));
    let server = Running(child, port);
    let (from_built, built_ids) = end_three_calls(server.1, &built_data, &built_ana);
    drop(server);

    // Declined, past its time, and its grant revoked; each request that
    // ended a call names the run that records it.
    assert_eq!(
        from_serve,
        vec![(200, json!({ "status": "declined" }), true), (410, json!({ "error": "confirmation_expired" }), true), (204, json!(""), true)],
        "corvid serve ends each call and names the run that records it"
    );
    let mut from_serve_as_built_names_runs = from_serve.clone();
    for answer in &mut from_serve_as_built_names_runs {
        answer.2 = false;
    }
    assert_eq!(
        from_built, from_serve_as_built_names_runs,
        "the built server answers as corvid serve does; if its answers now name their runs, compare them whole"
    );

    // Each held call is a run (#1339), and each request that ended one, or
    // made or revoked the grant, is a run of its own holding why.
    let request = |method: &str, route: &str| ("route.request".to_string(), json!({ "method": method, "route": route }));
    let confirmation = |call: &str, status: &str| {
        ("assistant.confirmation".to_string(), json!({ "confirmation": call, "action": "tag_card", "actor": "ana", "status": status }))
    };
    let held = |call: &str| vec![request("POST", "/actions/tag_card"), confirmation(call, "proposed")];
    let expected = sorted(vec![
        held("<the declined call>"),
        held("<the expired call>"),
        held("<the revoked call>"),
        vec![request("POST", "/__confirmations/{id}/decline"), confirmation("<the declined call>", "declined")],
        vec![request("POST", "/__confirmations/{id}/confirm"), confirmation("<the expired call>", "expired")],
        vec![
            request("POST", "/__delegations"),
            (
                "delegation".to_string(),
                json!({
                    "status": "created",
                    "delegation": "<the grant>",
                    "label": "Desk assistant",
                    "actor": "ana",
                    "actions": [{ "action": "tag_card", "mode": "confirm" }],
                    "expires_ms": "<varies>",
                }),
            ),
        ],
        vec![
            request("DELETE", "/__delegations/{id}"),
            ("delegation".to_string(), json!({ "status": "revoked", "delegation": "<the grant>", "actor": "ana" })),
            confirmation("<the revoked call>", "revoked"),
        ],
    ]);
    let from_serve_runs = runs(serve_traces.path(), &serve_ids);
    assert_eq!(from_serve_runs, expected, "corvid serve records each ending in a run of the request that ended it");

    let as_built_records_them = sorted(
        from_serve_runs
            .into_iter()
            .map(|run| match run.first() {
                Some((name, payload))
                    if name == "route.request" && BUILT_RUNS_WITHOUT_THEIR_REQUEST.iter().any(|route| payload["route"] == json!(route)) =>
                {
                    run[1..].to_vec()
                }
                _ => run,
            })
            .collect(),
    );
    assert_eq!(
        runs(built_traces.path(), &built_ids),
        as_built_records_them,
        "the built server records every run as corvid serve does, but for the runs listed in BUILT_RUNS_WITHOUT_THEIR_REQUEST; \
         if it now records a route's request, take that route off the list"
    );
}
