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
//! and nothing the handler did. An action's call is held to the same rule:
//! its run opens before its input is read, and every refusal given in that
//! run, whatever its status, says why.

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

/// What each of `requests` was answered: its status, its body, and
/// whether the answer named a run.
fn answers(port: u16, requests: &[(&'static str, &str, &str, &str)]) -> Vec<(&'static str, u16, serde_json::Value, bool)> {
    requests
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
    let from_serve = answers(serve.1, &REQUESTS);
    drop(serve);
    let server = built(dir.path(), built_traces.path());
    let from_built = answers(server.1, &REQUESTS);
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

const NOTE_FORMS: &str = r#"type Note:
    title: String
    pages: Int

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server notes:
    route POST "/notes" body Note -> json String:
        return body.title

    route POST "/notes/form" form Note -> json String:
        return body.title
"#;

/// The requests to [`NOTE_FORMS`], by name: what each sends (method,
/// path, media type, body).
fn route_refusals() -> Vec<(&'static str, &'static str, &'static str, &'static str, String)> {
    let too_large = format!(r#"{{"title":"{}","pages":3}}"#, "x".repeat(corvid_driver::request_limits::REQUEST_BODY_LIMIT_BYTES));
    vec![
        ("a body too large", "POST", "/notes", "application/json", too_large),
        ("a form in another media type", "POST", "/notes/form", "application/json", r#"{"title":"Secret plan","pages":3}"#.to_string()),
        ("a form", "POST", "/notes/form", "application/x-www-form-urlencoded", "title=Draft&pages=3".to_string()),
    ]
}

/// What each of `requests` was answered: its status, its body, and
/// whether the answer named a run.
fn route_refusal_answers(port: u16, requests: &[(&'static str, &str, &str, &str, String)]) -> Vec<(&'static str, u16, serde_json::Value, bool)> {
    requests
        .iter()
        .map(|(name, method, path, media_type, body)| {
            let (status, headers, value) = serve_support::request_as(port, method, path, media_type, body, &[]).expect("the server answers");
            let names_its_run = headers.iter().any(|(header, value)| header == "corvid-run" && !value.is_empty());
            (*name, status, value, names_its_run)
        })
        .collect()
}

/// The route refusals a built server answers before its run opens, so it
/// names no run and records none (readiness item 429, built half open): its
/// server checks a form's media type before it starts the route's runner
/// (`build/server_render.rs`, `handle_app`). When the runner answers them
/// inside the run, this list empties and both servers are compared whole.
const BUILT_ANSWERS_BEFORE_ITS_RUN: [&str; 1] = ["a form in another media type"];

/// Every refusal a route answers inside the request's run says why in that
/// run, whatever its status (readiness item 429): a form sent in another
/// media type (415) is recorded as `request.refused` as a refused value
/// (400) is, and nothing it sent. A body over the server's limit (413) is
/// answered before the request reaches its route, on both servers, so it
/// is no run on either.
#[test]
fn a_routes_every_refusal_says_why_in_its_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTE_FORMS).unwrap();
    let (serve_traces, built_traces) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let requests = route_refusals();

    let serve = served(dir.path(), serve_traces.path());
    let from_serve = route_refusal_answers(serve.1, &requests);
    drop(serve);
    let server = built(dir.path(), built_traces.path());
    let from_built = route_refusal_answers(server.1, &requests);
    drop(server);

    // Each refusal is answered in the public failure body, with a code a
    // caller can match on: a body too large was answered in axum's own
    // plain-text words on serve, and in `body_too_large` on a built server.
    let said: Vec<(&str, u16, serde_json::Value, bool)> =
        from_serve.iter().map(|(name, status, body, run)| (*name, *status, body.get("error").cloned().unwrap_or(body.clone()), *run)).collect();
    assert_eq!(
        said,
        vec![
            ("a body too large", 413, serde_json::json!("body_too_large"), false),
            ("a form in another media type", 415, serde_json::json!("unsupported_media_type"), true),
            ("a form", 200, serde_json::json!("Draft"), true),
        ],
        "corvid serve: {from_serve:#?}"
    );
    let from_serve_as_built: Vec<_> = from_serve
        .iter()
        .map(|(name, status, said, names_its_run)| (*name, *status, said.clone(), *names_its_run && !BUILT_ANSWERS_BEFORE_ITS_RUN.contains(name)))
        .collect();
    assert_eq!(
        from_built, from_serve_as_built,
        "the built server answers every request as corvid serve does, but for the refusals it answers before its run opens; \
         if it now names a run for one, take it off BUILT_ANSWERS_BEFORE_ITS_RUN"
    );

    let request = || ("route.request".to_string(), serde_json::json!({ "method": "POST", "route": "/notes/form" }));
    let refused = vec![request(), ("request.refused".to_string(), serde_json::json!({ "status": 415, "error": "unsupported_media_type" }))];
    let from_serve_runs = runs(serve_traces.path());
    let mut expected = vec![(refused, false), (vec![request()], true)];
    expected.sort_by_key(|run| format!("{run:?}"));
    assert_eq!(from_serve_runs, expected, "corvid serve records the form refused for its media type as a run that says why, and the body too large as none");
    assert!(!format!("{from_serve_runs:?}").contains("Secret plan"), "a run holds something a request sent: {from_serve_runs:?}");

    // The only refused run here is the form's in another media type.
    let built_has_no_run_for_it = BUILT_ANSWERS_BEFORE_ITS_RUN.contains(&"a form in another media type");
    let expected_built: Vec<_> = from_serve_runs
        .iter()
        .filter(|(events, _)| !(built_has_no_run_for_it && events.iter().any(|(name, _)| name == "request.refused")))
        .cloned()
        .collect();
    assert_eq!(
        runs(built_traces.path()),
        expected_built,
        "the built server records every request as corvid serve does, but for the refusals it answers before its run opens; \
         if it now records one, take it off BUILT_ANSWERS_BEFORE_ITS_RUN"
    );
}

const NOTE_ACTION: &str = r#"type Note:
    title: String
    pages: Int

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

action add_note(note: Note) -> String requires anyone:
    return note.title
"#;

/// The calls to the action, by name: an input its types refuse, a body
/// that is not JSON, and one that runs.
const ACTION_CALLS: [(&str, &str, &str, &str); 3] = [
    ("an input refused", "POST", "/actions/add_note", r#"{"title":"Draft","pages":"many"}"#),
    ("an input not JSON", "POST", "/actions/add_note", "{not json"),
    ("a note", "POST", "/actions/add_note", r#"{"title":"Draft","pages":3}"#),
];

/// An action's call is a run from the moment its caller is let in, so an
/// input refused before the action runs is a run too, on both servers. A
/// built server reads the input inside its run (`corvid_action_input`);
/// `corvid serve` used to read it before opening the run, so a refused
/// input left no run there and its answer named none.
#[test]
fn a_refused_action_input_is_a_run_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTE_ACTION).unwrap();
    let (serve_traces, built_traces) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let serve = served(dir.path(), serve_traces.path());
    let from_serve = answers(serve.1, &ACTION_CALLS);
    drop(serve);
    let server = built(dir.path(), built_traces.path());
    let from_built = answers(server.1, &ACTION_CALLS);
    drop(server);

    let refused = &from_serve[0];
    assert_eq!(refused.1, 400, "corvid serve, an input refused: {:?}", refused.2);
    let not_json = &from_serve[1];
    assert_eq!((not_json.1, not_json.2["error"].as_str()), (400, Some("invalid_json")), "corvid serve, an input not JSON: {:?}", not_json.2);
    assert_eq!((from_serve[2].1, &from_serve[2].2), (200, &serde_json::json!("Draft")), "corvid serve runs a good call");
    for (name, _, _, names_its_run) in &from_serve {
        assert!(names_its_run, "corvid serve answered {name} without naming its run");
    }
    assert_eq!(from_built, from_serve, "the built server answers every call as corvid serve does");

    let from_serve_runs = runs(serve_traces.path());
    let request = vec![("route.request".to_string(), serde_json::json!({ "method": "POST", "route": "/actions/add_note" }))];
    // Each refused call's run ends with its status and the code its answer
    // carries, and nothing it sent (readiness item 399).
    let refused_with = |answer: &serde_json::Value| {
        let mut events = request.clone();
        events.push(("request.refused".to_string(), serde_json::json!({ "status": 400, "error": answer["error"] })));
        (events, false)
    };
    let mut expected_refused = vec![refused_with(&from_serve[0].2), refused_with(&from_serve[1].2)];
    expected_refused.sort_by_key(|run| format!("{run:?}"));
    let refused_runs: Vec<_> = from_serve_runs.iter().filter(|(_, handled)| !handled).cloned().collect();
    assert_eq!(refused_runs, expected_refused, "corvid serve records each refused call as a run holding its request and why it was refused: {from_serve_runs:?}");
    assert_eq!(from_serve_runs.len(), 3, "corvid serve records each call as one run: {from_serve_runs:?}");
    assert_eq!(runs(built_traces.path()), from_serve_runs, "the built server records every call as corvid serve does");
}

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action move_card(card: Int, to: String) -> String requires permission("board.edit"):
    return "moved " + card.to_string() + " to " + to

action ping() -> String requires anyone:
    return "pong"

action count(from: Int) -> Stream<Int> requires authenticated:
    yield from
    yield from + 1

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server app:
    retries answered for: 24 hours
"#;

/// `command` given a data directory, the CSRF secret, a sign-in provider
/// and somewhere to write its traces.
fn signed_in_settings<'a>(command: &'a mut Command, data: &Path, traces: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_TEST_TRACE_DIR", traces)
}

/// The calls refused before the action runs, and one that runs, by name:
/// what each sends (action, media type, body) and whether it is sent as
/// the signed-in editor and with which `Idempotency-Key`.
const REFUSED_CALLS: [(&str, &str, &str, &str, bool, Option<&str>); 7] = [
    ("an input in a media type no action reads", "ping", "text/plain", "hello", false, None),
    ("a key on an action anyone may call", "ping", "application/json", "{}", false, Some("p1")),
    ("a key that is not one", "move_card", "application/json", r#"{"card":3,"to":"Done"}"#, true, Some("two words")),
    ("a key on an action that answers a stream", "count", "application/json", r#"{"from":1}"#, true, Some("count-1")),
    ("a keyed call", "move_card", "application/json", r#"{"card":3,"to":"Done"}"#, true, Some("move-3")),
    ("the key reused for another input", "move_card", "application/json", r#"{"card":4,"to":"Done"}"#, true, Some("move-3")),
    ("an input refused", "move_card", "application/json", r#"{"card":"three","to":"Done"}"#, true, None),
];

/// What each of [`REFUSED_CALLS`] was answered: its status, its body, and
/// whether the answer named a run.
fn refused_call_answers(port: u16, editor: &[(String, String)]) -> Vec<(&'static str, u16, serde_json::Value, bool)> {
    REFUSED_CALLS
        .iter()
        .map(|(name, action, media_type, body, signed_in, key)| {
            let mut headers = if *signed_in { editor.to_vec() } else { Vec::new() };
            if let Some(key) = key {
                headers = serve_support::with(&headers, ("Idempotency-Key", key));
            }
            let (status, answered, value) =
                serve_support::request_as(port, "POST", &format!("/actions/{action}"), media_type, body, &headers).expect("the server answers");
            let names_its_run = answered.iter().any(|(header, value)| header == "corvid-run" && !value.is_empty());
            (*name, status, value, names_its_run)
        })
        .collect()
}

/// The refusals a built server answers but does not yet record in the run
/// (readiness item 411, built half open): its route runner answers them
/// through `answer_envelope`, which records nothing. When it records them,
/// this list empties and both servers' runs are compared whole.
const NOT_YET_RECORDED_BY_A_BUILT_SERVER: [&str; 4] =
    ["unsupported_media_type", "retries_need_sign_in", "invalid_idempotency_key", "idempotency_key_reused"];

/// The calls a built server answers without naming their run in
/// `Corvid-Run`, where `corvid serve` names it (built half open).
const BUILT_ANSWER_NAMES_NO_RUN: [&str; 1] = ["a key on an action that answers a stream"];

/// Every refusal of an action call is recorded in the call's run as
/// `request.refused`, with its status and public error code and nothing
/// the call sent (readiness item 411): a media type no action reads (415),
/// each refusal of a keyed call (400, 422), and an input its types refuse
/// (400), whether the refusal comes before or after the input is read.
#[test]
fn every_refused_action_call_says_why_in_its_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), BOARD).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    std::fs::create_dir_all(&serve_data).unwrap();
    std::fs::create_dir_all(&built_data).unwrap();
    let serve_editor = serve_support::seed_actor(&serve_data, "ana", "editor");
    let built_editor = serve_support::seed_actor(&built_data, "ana", "editor");
    let (serve_traces, built_traces) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(signed_in_settings(&mut command, &serve_data, serve_traces.path()));
    let serve = Running(child, port);
    let from_serve = refused_call_answers(serve.1, &serve_editor);
    drop(serve);
    let mut command = serve_support::built_server(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(signed_in_settings(&mut command, &built_data, built_traces.path()));
    let server = Running(child, port);
    let from_built = refused_call_answers(server.1, &built_editor);
    drop(server);

    let codes: Vec<(&str, u16, Option<&str>)> = from_serve.iter().map(|(name, status, body, _)| (*name, *status, body["error"].as_str())).collect();
    assert_eq!(
        codes,
        vec![
            (REFUSED_CALLS[0].0, 415, Some("unsupported_media_type")),
            (REFUSED_CALLS[1].0, 400, Some("retries_need_sign_in")),
            (REFUSED_CALLS[2].0, 400, Some("invalid_idempotency_key")),
            (REFUSED_CALLS[3].0, 400, Some("retry_key_on_a_stream")),
            (REFUSED_CALLS[4].0, 200, None),
            (REFUSED_CALLS[5].0, 422, Some("idempotency_key_reused")),
            (REFUSED_CALLS[6].0, 400, Some("invalid_input")),
        ],
        "corvid serve: {from_serve:#?}"
    );
    for (name, _, _, names_its_run) in &from_serve {
        assert!(names_its_run, "corvid serve answered {name} without naming its run");
    }
    // A built server answers each call alike, but its refusal of a key on a
    // stream names no run yet (built half open).
    let from_serve_as_built_names_runs: Vec<_> = from_serve
        .iter()
        .map(|(name, status, body, names_its_run)| (*name, *status, body.clone(), *names_its_run && !BUILT_ANSWER_NAMES_NO_RUN.contains(name)))
        .collect();
    assert_eq!(
        from_built, from_serve_as_built_names_runs,
        "the built server answers every call as corvid serve does, but for the answers it does not name a run in yet; \
         if it now names one, take the call off BUILT_ANSWER_NAMES_NO_RUN"
    );

    // Each refused call's run is its request, then why it was refused, and
    // nothing it sent; the keyed call that ran is a run of its own.
    let from_serve_runs = runs(serve_traces.path());
    let mut refused_runs: Vec<_> = from_serve_runs.iter().filter(|(_, handled)| !handled).cloned().collect();
    let mut expected: Vec<_> = from_serve
        .iter()
        .filter(|(_, status, ..)| *status != 200)
        .zip(REFUSED_CALLS.iter().filter(|call| call.0 != REFUSED_CALLS[4].0))
        .map(|((_, status, body, _), call)| {
            let events = vec![
                ("route.request".to_string(), serde_json::json!({ "method": "POST", "route": format!("/actions/{}", call.1) })),
                ("request.refused".to_string(), serde_json::json!({ "status": status, "error": body["error"] })),
            ];
            (events, false)
        })
        .collect();
    expected.sort_by_key(|run| format!("{run:?}"));
    refused_runs.sort_by_key(|run| format!("{run:?}"));
    assert_eq!(refused_runs, expected, "corvid serve records each refused call as a run holding its request and why it was refused: {from_serve_runs:#?}");
    assert_eq!(from_serve_runs.len(), REFUSED_CALLS.len(), "corvid serve records each call as one run: {from_serve_runs:#?}");
    for (events, _) in &from_serve_runs {
        let text = format!("{events:?}");
        assert!(!text.contains("hello") && !text.contains("three") && !text.contains("two words"), "a run holds something a call sent: {text}");
    }

    // The built server records the same runs, but for the refusals it does
    // not record yet: their runs hold only their request there.
    let mut expected_built: Vec<_> = from_serve_runs
        .iter()
        .map(|(events, handled)| {
            let kept = events
                .iter()
                .filter(|(name, payload)| {
                    !(name == "request.refused" && NOT_YET_RECORDED_BY_A_BUILT_SERVER.iter().any(|code| payload["error"] == *code))
                })
                .cloned()
                .collect::<Vec<_>>();
            (kept, *handled)
        })
        .collect();
    expected_built.sort_by_key(|run| format!("{run:?}"));
    assert_eq!(
        runs(built_traces.path()),
        expected_built,
        "the built server records every call as corvid serve does, but for the refusals it does not record yet; \
         if it now records one, take its code off NOT_YET_RECORDED_BY_A_BUILT_SERVER"
    );
}

const DURABLE: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        sorter: "tickets.sort"

model fast:
    provider: openai
    name: "gpt-4o-mini"

prompt classify(text: String) -> String:
    route:
        _ -> fast
    with batch
    "Classify {text}"

action sort_ticket(text: String) -> String requires permission("tickets.sort"):
    return classify(text)

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server app:
    runs kept: 168 hours
    runs at once: 4
"#;

/// A plain call to an action that runs as a durable job is refused (409),
/// after its caller is let in and its input read, and its run says so.
/// Only `corvid serve` serves such an action: a built server refuses to be
/// built from it until it gives run receipts.
#[test]
fn a_plain_call_to_a_durable_action_says_why_in_its_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DURABLE).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let sorter = serve_support::seed_actor(&data, "ana", "sorter");
    let traces = tempfile::tempdir().unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(signed_in_settings(&mut command, &data, traces.path()));
    let serve = Running(child, port);
    let (status, headers, body) =
        serve_support::request(serve.1, "POST", "/actions/sort_ticket", r#"{"text":"printer on fire"}"#, &sorter).expect("the server answers");
    drop(serve);

    assert_eq!((status, body["error"].as_str()), (409, Some("respond_async_required")), "{body}");
    assert!(headers.iter().any(|(header, value)| header == "corvid-run" && !value.is_empty()), "the refusal names its run");
    let expected = vec![(
        vec![
            ("route.request".to_string(), serde_json::json!({ "method": "POST", "route": "/actions/sort_ticket" })),
            ("request.refused".to_string(), serde_json::json!({ "status": 409, "error": "respond_async_required" })),
        ],
        false,
    )];
    assert_eq!(runs(traces.path()), expected, "the refused call's run holds its request and why it was refused, and nothing it sent");
}
