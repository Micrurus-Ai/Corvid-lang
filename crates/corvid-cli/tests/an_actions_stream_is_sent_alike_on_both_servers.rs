//! An action that answers a stream, on both servers. `corvid serve` sends
//! a `Stream<T>` action's answer as Server-Sent Events in the one stream
//! protocol (`chunk`, `completed`, `failed`), as it sends a route's, and
//! the person's record of the call waits for the stream to end: succeeded
//! with the items sent, failed with the stream's own failure, or cancelled
//! when its caller leaves. The server `corvid build --target server` makes
//! does the same, from the same program: the events, a stream that fails,
//! a refused input, an input sent as a type the action does not read, a
//! call with no one signed in, a caller who leaves, and the records. A
//! runtime error found in the C runtime (a list read past its end, a text
//! breaking its rule) fails the stream as one found in Rust does.

mod serve_support;

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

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

action fail_after_two(zero: Int) -> Stream<Int> requires authenticated:
    yield 1
    yield 2
    yield 10 / zero

action past_the_end(at: Int) -> Stream<Int> requires authenticated:
    yield 1
    yield [1, 2][at]

type Tag:
    name: String where len_between(1, 3)

action tagged(name: String) -> Stream<String> requires authenticated:
    yield "ok"
    t = Tag(name)
    yield t.name

action keep_counting(from: Int) -> Stream<Int> requires authenticated:
    n = from
    while true:
        yield n
        n = n + 1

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
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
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
    call_action(port, "watch", content_type, input, headers)
}

fn call_action(port: u16, action: &str, content_type: &str, input: &str, headers: &[(String, String)]) -> Answered {
    let (status, headers, body) = serve_support::request_as(port, "POST", &format!("/actions/{action}"), content_type, input, headers).expect("the server answers");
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

/// Start an endless stream, read its first item, and leave: the record is
/// pending while the stream is sent, then cancelled with the items sent,
/// returned without the count, which depends on how far the stream ran.
fn leave_a_stream(port: u16, person: &[(String, String)]) -> (Value, Value) {
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    connection.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let body = json!({"from": 1}).to_string();
    let mut head = format!("POST /actions/keep_counting HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", body.len());
    for (name, value) in person {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(connection, "{head}\r\n{body}").unwrap();
    let mut reader = BufReader::new(connection);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.contains(" 200 "), "the stream opens: {line}");
    loop {
        line.clear();
        assert!(reader.read_line(&mut line).unwrap() > 0, "the stream sends an item");
        if line.trim_end() == "event: chunk" {
            break;
        }
    }
    let running = last_execution(port, person);
    drop(reader);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut ended = loop {
        let execution = last_execution(port, person);
        if execution["status"] != "pending" {
            break execution;
        }
        assert!(Instant::now() < deadline, "the record ends once the caller has left");
        std::thread::sleep(Duration::from_millis(100));
    };
    let sent = ended.as_object_mut().unwrap().remove("items_sent");
    assert!(sent.as_ref().and_then(Value::as_u64).is_some_and(|n| n >= 1), "it says how many items were sent: {sent:?}");
    (running, ended)
}

/// The execution of the person's latest call, without its time.
fn last_execution(port: u16, person: &[(String, String)]) -> Value {
    let feed = record(port, person);
    let latest = feed["activity"].as_array().and_then(|calls| calls.iter().find(|call| call["action"] == "keep_counting")).cloned();
    latest.map(|call| call["execution"].clone()).unwrap_or(Value::Null)
}

fn the_calls(port: u16, ana: &[(String, String)]) -> (Vec<Answered>, Value, (Value, Value)) {
    let browser = serve_support::with(ana, ("Accept", "text/html,application/xhtml+xml"));
    let answers = vec![
        call(port, "application/json", r#"{"from": 10}"#, ana),
        call(port, "application/json", r#"{"from": 20}"#, &browser),
        call(port, "application/json", r#"{"from": "ten"}"#, ana),
        call(port, "text/plain", "ten", ana),
        call(port, "application/json", r#"{"from": 10}"#, &[]),
        call_action(port, "fail_after_two", "application/json", r#"{"zero": 0}"#, ana),
        call_action(port, "past_the_end", "application/json", r#"{"at": 5}"#, ana),
        call_action(port, "tagged", "application/json", r#"{"name": "a \"long\" name"}"#, ana),
    ];
    let records = record(port, ana);
    let left = leave_a_stream(port, ana);
    (answers, records, left)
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

    let (answers, feed, left) = &from_serve;
    assert_eq!(answers[0].status, 200, "{answers:#?}");
    assert_eq!(answers[0].media_type.as_deref(), Some("text/event-stream"));
    assert_eq!(
        answers[0].body,
        json!("event: chunk\ndata: 11\nevent: chunk\ndata: 12\nevent: chunk\ndata: 13\nevent: completed\ndata: null"),
        "the stream's items, then its end"
    );
    assert_eq!((answers[2].status, answers[3].status, answers[4].status), (400, 415, 401), "{answers:#?}");
    let failing = answers[5].body.as_str().unwrap_or_else(|| panic!("a stream of events: {answers:#?}"));
    assert!(failing.starts_with("event: chunk\ndata: 1\nevent: chunk\ndata: 2\nevent: failed"), "{failing}");
    let detail: Value = serde_json::from_str(failing.lines().last().unwrap().trim_start_matches("data: ")).unwrap();
    let calls = feed["activity"].as_array().unwrap_or_else(|| panic!("{feed}"));
    assert_eq!(calls.len(), 5, "{feed}");
    let execution = |action: &str| calls.iter().find(|call| call["action"] == action).map(|call| call["execution"].clone());
    assert_eq!(execution("fail_after_two"), Some(json!({"status": "failed", "error": {"public": detail["detail"]}, "items_sent": 2})), "{feed}");
    // A runtime error the C runtime finds (a list read past its end, a
    // text breaking its rule) ends the stream and its record the same way.
    for (at, action, items) in [(6, "past_the_end", 1), (7, "tagged", 1)] {
        let failing = answers[at].body.as_str().unwrap_or_else(|| panic!("a stream of events: {answers:#?}"));
        assert!(failing.contains("event: failed"), "{action}: {failing}");
        let detail: Value = serde_json::from_str(failing.lines().last().unwrap().trim_start_matches("data: ")).unwrap();
        assert_eq!(execution(action), Some(json!({"status": "failed", "error": {"public": detail["detail"]}, "items_sent": items})), "{action}: {feed}");
    }
    assert!(calls.iter().filter(|call| call["action"] == "watch").all(|call| call["execution"] == json!({"status": "succeeded", "result": null, "items_sent": 3})), "{feed}");
    assert_eq!(left.0, json!({"status": "pending"}), "not ended while the stream is still being sent");
    assert_eq!(left.1, json!({"status": "cancelled", "reason": "the caller left before the stream ended"}));
    assert_eq!(from_built.0, from_serve.0, "the built server answers each call as corvid serve does");
    assert_eq!(from_built.1, from_serve.1, "the built server records each call as corvid serve does");
    assert_eq!(from_built.2, from_serve.2, "the built server records a caller who left as corvid serve does");
}
