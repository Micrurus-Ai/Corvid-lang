//! A request that reaches its route's handler stage is a run, on both
//! servers, even when its path, query or body is refused before the
//! handler starts (`docs/proposals/a-webhook-check-is-traced-alike.md`,
//! "A request's run opens before its body is read"). A built server's
//! runner opens its run before it reads the request; `corvid serve` used
//! to open it only once every value had decoded, so a refused request
//! left no run there and one on a built server.
//!
//! The same requests go to both servers. Each is answered alike, each
//! answer names its run in `Corvid-Run`, and each server's traces hold
//! the same runs: a refused request's run is its `route.request`, then a
//! `request.refused` naming its status and error code and nothing it sent,
//! and nothing the handler did.

mod serve_support;

use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::path::Path;
use std::process::{Child, Command};

const NOTES: &str = r#"type Note:
    title: String
    pages: Int

type Search:
    words: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server notes:
    route POST "/notes" body Note -> json String:
        return body.title

    route GET "/notes/{id: Int}" -> json Int:
        return path.id

    route GET "/search" query Search -> json String:
        return query.words
"#;

/// A server and its port, stopped when dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn served(dir: &Path, traces: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .env("CORVID_TEST_TRACE_DIR", traces)
        .current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port)
}

fn built(dir: &Path, traces: &Path) -> Running {
    let mut command = serve_support::built_server(dir);
    command.env("CORVID_TEST_TRACE_DIR", traces);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port)
}

/// The requests, by name: three refused before the handler starts, one
/// for each of path, query and body, a body that is not JSON, and one
/// that runs.
const REQUESTS: [(&str, &str, &str, &str); 5] = [
    ("a body refused", "POST", "/notes", r#"{"title":"Draft","pages":"many"}"#),
    ("a body not JSON", "POST", "/notes", "{not json"),
    ("a path refused", "GET", "/notes/seven", ""),
    ("a query refused", "GET", "/search", ""),
    ("a note", "POST", "/notes", r#"{"title":"Draft","pages":3}"#),
];

/// What each request was answered: its status, its body, and whether the
/// answer named a run.
fn answers(port: u16) -> Vec<(&'static str, u16, serde_json::Value, bool)> {
    REQUESTS
        .iter()
        .map(|(name, method, path, body)| {
            let (status, headers, value) = serve_support::request(port, method, path, body, &[]).expect("the server answers");
            let names_its_run = headers.iter().any(|(header, value)| header == "corvid-run" && !value.is_empty());
            (*name, status, value, names_its_run)
        })
        .collect()
}

/// Each run in `traces`: its host events, by name and payload, and
/// whether its handler started. Sorted, so two servers' runs compare
/// whatever order their files are listed in.
fn runs(traces: &Path) -> Vec<(Vec<(String, serde_json::Value)>, bool)> {
    let mut runs: Vec<_> = std::fs::read_dir(traces)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .map(|path| {
            let events = read_events_from_path(&path).unwrap_or_else(|error| panic!("{} does not read as a trace: {error}", path.display()));
            let host = events
                .iter()
                .filter_map(|event| match event {
                    TraceEvent::HostEvent { name, payload, .. } => Some((name.clone(), payload.clone())),
                    _ => None,
                })
                .collect();
            let handled = events.iter().any(|event| matches!(event, TraceEvent::RunStarted { .. }));
            (host, handled)
        })
        .collect();
    runs.sort_by_key(|run| format!("{run:?}"));
    runs
}

#[test]
fn a_refused_request_is_a_run_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTES).unwrap();
    let (serve_traces, built_traces) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let serve = served(dir.path(), serve_traces.path());
    let from_serve = answers(serve.1);
    drop(serve);
    let server = built(dir.path(), built_traces.path());
    let from_built = answers(server.1);
    drop(server);

    let expected = [
        ("a body refused", 400, "invalid_body"),
        ("a body not JSON", 400, "invalid_json"),
        ("a path refused", 400, "invalid_path_param"),
        ("a query refused", 400, "invalid_query"),
    ];
    for (name, status, error) in expected {
        let answer = from_serve.iter().find(|(case, ..)| *case == name).unwrap();
        assert_eq!((answer.1, answer.2["error"].as_str()), (status, Some(error)), "corvid serve, {name}: {:?}", answer.2);
    }
    for (name, _, _, names_its_run) in &from_serve {
        assert!(names_its_run, "corvid serve answered {name} without naming its run");
    }
    assert_eq!(from_built, from_serve, "the built server answers every request as corvid serve does");

    let request = |method: &str, route: &str| vec![("route.request".to_string(), serde_json::json!({ "method": method, "route": route }))];
    // A refused request's run ends with its status and error code, and
    // nothing it sent (readiness item 399).
    let refused = |method: &str, route: &str, error: &str| {
        let mut events = request(method, route);
        events.push(("request.refused".to_string(), serde_json::json!({ "status": 400, "error": error })));
        events
    };
    let from_serve_runs = runs(serve_traces.path());
    let mut expected_runs = vec![
        (refused("POST", "/notes", "invalid_body"), false),
        (refused("POST", "/notes", "invalid_json"), false),
        (refused("GET", "/notes/{id}", "invalid_path_param"), false),
        (refused("GET", "/search", "invalid_query"), false),
        (request("POST", "/notes"), true),
    ];
    expected_runs.sort_by_key(|run| format!("{run:?}"));
    assert_eq!(from_serve_runs, expected_runs, "corvid serve records each request as a run, a refused one too");
    assert_eq!(runs(built_traces.path()), from_serve_runs, "the built server records every request as corvid serve does");
}
