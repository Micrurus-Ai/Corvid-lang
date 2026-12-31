//! A person's record of an action that answers a stream, through a real
//! `corvid serve`: the call stays pending while its stream is sent, and is
//! written once, when the stream ends: succeeded with the number of items
//! sent, failed with the stream's own failure, or cancelled because the
//! caller went away.

mod serve_support;

use serde_json::{json, Value};
use serve_support::CSRF_SECRET;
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

action count_to_three(from: Int) -> Stream<Int> requires authenticated:
    for i in [0, 1, 2]:
        yield from + i

action fail_after_two(zero: Int) -> Stream<Int> requires authenticated:
    yield 1
    yield 2
    yield 10 / zero

action keep_counting(from: Int) -> Stream<Int> requires authenticated:
    n = from
    while true:
        yield n
        n = n + 1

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
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve")
            .arg(dir.join("main.cor"))
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .current_dir(dir),
    );
    (Served(child), port)
}

/// The event lines of a whole event stream, without the chunk sizes.
fn events(port: u16, action: &str, input: Value, person: &[(String, String)]) -> Vec<String> {
    let (status, _, body) = serve_support::request(port, "POST", &format!("/actions/{action}"), &input.to_string(), person).expect("the server answers");
    assert_eq!(status, 200, "{body}");
    let text = body.as_str().unwrap_or_else(|| panic!("a stream of events: {body}"));
    text.lines().filter(|line| line.starts_with("event: ") || line.starts_with("data: ")).map(str::to_string).collect()
}

/// The person's record of their calls of `action`.
fn records_of(port: u16, person: &[(String, String)], action: &str) -> Vec<Value> {
    let (status, _, feed) = serve_support::request(port, "GET", "/__activity", "", person).expect("the server answers");
    assert_eq!(status, 200, "{feed}");
    feed["activity"].as_array().unwrap().iter().filter(|entry| entry["action"] == action).cloned().collect()
}

/// The one record of `action`, its execution without its time.
fn execution_of(port: u16, person: &[(String, String)], action: &str) -> Value {
    let records = records_of(port, person, action);
    assert_eq!(records.len(), 1, "one record per call: {records:?}");
    let mut execution = records[0]["execution"].clone();
    if let Some(fields) = execution.as_object_mut() {
        if fields.contains_key("status") && fields["status"] != "pending" {
            assert!(fields.remove("at_ms").and_then(|at| at.as_u64()).is_some(), "an ended call says when: {execution:?}");
        }
    }
    execution
}

#[test]
fn a_streamed_call_is_recorded_once_when_its_stream_ends() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let (_served, port) = start(dir.path());

    // A stream that ends: three items, then `completed`.
    let sent = events(port, "count_to_three", json!({"from": 5}), &ana);
    assert_eq!(sent.iter().filter(|line| *line == "event: chunk").count(), 3, "{sent:?}");
    assert_eq!(sent.last().map(String::as_str), Some("data: null"), "{sent:?}");
    assert_eq!(execution_of(port, &ana, "count_to_three"), json!({"status": "succeeded", "result": null, "items_sent": 3}));

    // A stream that fails after two items: the record keeps the failure the
    // `failed` event carried.
    let sent = events(port, "fail_after_two", json!({"zero": 0}), &ana);
    assert_eq!(sent.iter().filter(|line| *line == "event: chunk").count(), 2, "{sent:?}");
    let at = sent.iter().position(|line| line == "event: failed").unwrap_or_else(|| panic!("the stream fails: {sent:?}"));
    let failed: Value = serde_json::from_str(sent[at + 1].trim_start_matches("data: ")).unwrap();
    let detail = failed["detail"].as_str().expect("the failure's sentence");
    assert_eq!(execution_of(port, &ana, "fail_after_two"), json!({"status": "failed", "error": {"public": detail}, "items_sent": 2}));

    // A stream that never ends: pending while it is sent, then cancelled
    // when its caller goes away.
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    connection.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let body = json!({"from": 1}).to_string();
    let mut head = format!("POST /actions/keep_counting HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", body.len());
    for (name, value) in &ana {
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
    let running = execution_of(port, &ana, "keep_counting");
    assert_eq!(running, json!({"status": "pending"}), "not succeeded while the stream is still being sent");

    drop(reader);
    let deadline = Instant::now() + Duration::from_secs(20);
    let ended = loop {
        let execution = execution_of(port, &ana, "keep_counting");
        if execution["status"] != "pending" {
            break execution;
        }
        assert!(Instant::now() < deadline, "the record ends once the caller has left");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(ended["status"], "cancelled", "{ended}");
    assert_eq!(ended["reason"], "the caller left before the stream ended", "{ended}");
    assert!(ended["items_sent"].as_u64().is_some_and(|n| n >= 1), "it says how many items were sent: {ended}");

    // One record per call, three calls.
    let (_, _, feed) = serve_support::request(port, "GET", "/__activity", "", &ana).unwrap();
    assert_eq!(feed["activity"].as_array().map(Vec::len), Some(3), "{feed}");
}
