//! An action that answers a stream, on both servers. `corvid serve` sends
//! a `Stream<T>` action's answer as Server-Sent Events in the one stream
//! protocol (`chunk`, `completed`, `failed`), as it sends a route's, and
//! the person's record of the call says it answered a stream. The server
//! `corvid build --target server` makes does the same, from the same
//! program: the events, a refused input, an input sent as a type the
//! action does not read, a call with no one signed in, and the record.

mod serve_support;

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

agent count(n: Int) -> Stream<Int>:
    for i in [1, 2, 3]:
        yield i + n

action watch(from: Int) -> Stream<Int> requires authenticated:
    return count(from)

traces: none
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

/// What a call was answered: its status, its media type and its body.
#[derive(Debug, Clone, PartialEq)]
struct Answered {
    status: u16,
    media_type: Option<String>,
    body: Value,
}

fn call(port: u16, content_type: &str, input: &str, headers: &[(String, String)]) -> Answered {
    let (status, headers, body) = serve_support::request_as(port, "POST", "/actions/watch", content_type, input, headers).expect("the server answers");
    let media_type = headers.iter().find(|(name, _)| name == "content-type").map(|(_, value)| value.split(';').next().unwrap_or_default().trim().to_string());
    // A stream's events, read out of their chunks.
    let body = match body.as_str() {
        Some(text) if media_type.as_deref() == Some("text/event-stream") => Value::String(events(text)),
        _ => body,
    };
    Answered { status, media_type, body }
}

/// The event lines of a chunked event stream, without the chunk sizes.
fn events(raw: &str) -> String {
    raw.lines().filter(|line| line.starts_with("event: ") || line.starts_with("data: ")).collect::<Vec<_>>().join("\n")
}

/// The person's record of their calls, without the times and ids each
/// server gives its own.
fn record(port: u16, person: &[(String, String)]) -> Value {
    let (_, _, mut feed) = serve_support::request(port, "GET", "/__activity", "", person).expect("the server answers");
    for entry in feed["activity"].as_array_mut().into_iter().flatten() {
        let entry = entry.as_object_mut().unwrap();
        entry.remove("id");
        entry.remove("requested_ms");
        if let Some(execution) = entry.get_mut("execution").and_then(Value::as_object_mut) {
            execution.remove("at_ms");
        }
    }
    feed
}

fn the_calls(port: u16, ana: &[(String, String)]) -> (Vec<Answered>, Value) {
    let browser = serve_support::with(ana, ("Accept", "text/html,application/xhtml+xml"));
    let answers = vec![
        call(port, "application/json", r#"{"from": 10}"#, ana),
        call(port, "application/json", r#"{"from": 20}"#, &browser),
        call(port, "application/json", r#"{"from": "ten"}"#, ana),
        call(port, "text/plain", "ten", ana),
        call(port, "application/json", r#"{"from": 10}"#, &[]),
    ];
    (answers, record(port, ana))
}

#[test]
fn both_servers_stream_an_actions_answer_and_record_it_alike() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    std::fs::create_dir_all(&serve_data).unwrap();
    std::fs::create_dir_all(&built_data).unwrap();
    let serve_ana = serve_support::seed_actor(&serve_data, "ana", "editor");
    let built_ana = serve_support::seed_actor(&built_data, "ana", "editor");

    let from_serve = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &serve_data));
        let _served = Running(child);
        the_calls(port, &serve_ana)
    };
    let from_built = {
        let mut command = serve_support::built_server(dir.path());
        let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &built_data));
        let _built = Running(child);
        the_calls(port, &built_ana)
    };

    let (answers, feed) = &from_serve;
    assert_eq!(answers[0].status, 200, "{answers:#?}");
    assert_eq!(answers[0].media_type.as_deref(), Some("text/event-stream"));
    assert_eq!(
        answers[0].body,
        json!("event: chunk\ndata: 11\nevent: chunk\ndata: 12\nevent: chunk\ndata: 13\nevent: completed\ndata: null"),
        "the stream's items, then its end"
    );
    assert_eq!((answers[2].status, answers[3].status, answers[4].status), (400, 415, 401), "{answers:#?}");
    assert_eq!(feed["activity"].as_array().map(Vec::len), Some(2), "{feed}");
    assert_eq!(feed["activity"][0]["execution"], json!({ "status": "succeeded", "result": { "public": "a stream has no single JSON form" } }), "{feed}");
    assert_eq!(from_built.0, from_serve.0, "the built server answers each call as corvid serve does");
    assert_eq!(from_built.1, from_serve.1, "the built server records each call as corvid serve does");
}
