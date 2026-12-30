//! A connector operation that sends a `JsonValue` as its body and answers
//! one runs alike on the interpreter and as a built binary: the provider
//! receives the same request, and the answer reads the same. A build used
//! to refuse it (readiness 766).
//! (`docs/proposals/a-built-program-builds-json.md`)

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::sync::{Arc, Mutex};

const PROGRAM: &str = r#"import "std:json" use json_parse, json_get_object, json_get_int, json_get_string

effect http_write:
    cost: 1.0

type Filed:
    number: Int
    got: JsonValue

connector orders:
    base_url: "http://api.orders.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation file(order: JsonValue) -> JsonValue uses http_write:
        POST "/v1/orders" body order
    operation file_typed(order: JsonValue) -> Filed uses http_write:
        POST "/v1/orders" body order

agent parsed(text: String) -> JsonValue:
    return match json_parse(text):
        Ok(value) -> value
        Err(why) -> parsed("{}")

agent main() -> String uses http_write:
    order = parsed("{\"id\": 7, \"items\": [\"tea\", \"cup\"], \"note\": \"fragile \\\"glass\\\"\"}")
    filed = file(order)
    number = match json_get_int(filed, "number"):
        Ok(n) -> n.to_string()
        Err(why) -> "err: " + why
    got = match json_get_object(filed, "got"):
        Ok(g) -> g
        Err(why) -> parsed("{}")
    typed = file_typed(order)
    note = match json_get_string(typed.got, "note"):
        Ok(n) -> n
        Err(why) -> "err: " + why
    return number + " " + (got == order).to_string() + " " + typed.number.to_string() + " " + note
"#;

/// A loopback HTTP proxy standing in for the provider: it answers each
/// request with the body it received under `got`, and keeps each body.
fn provider() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&bodies);
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            let mut reader = BufReader::new(socket);
            let mut length = 0usize;
            let mut first = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if first.is_empty() {
                    first = line.trim().to_string();
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            kept.lock().unwrap().push(format!("{first} {body}"));
            let got: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
            let reply = serde_json::json!({ "number": 42, "got": got }).to_string();
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (url, bodies)
}

fn run(target: &str) -> (String, Vec<String>) {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src/main.cor"), PROGRAM).unwrap();
    std::fs::write(project.path().join("corvid.toml"), "[http]\nallow = [\"api.orders.example\"]\n").unwrap();
    let (proxy, bodies) = provider();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project.path())
        .args(["run", "src/main.cor", "--target", target, "--mode", "real"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env("HTTP_PROXY", &proxy)
        .env("http_proxy", &proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .env_remove("CORVID_HTTP_ALLOW")
        .env_remove("CORVID_CONNECTOR_MODE")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(output.status.success(), "{target}: stdout: {stdout}\nstderr: {stderr}");
    assert!(!stderr.contains("running via interpreter"), "{target} ran as asked: {stderr}");
    let received = bodies.lock().unwrap().clone();
    (stdout, received)
}

#[test]
fn a_connector_sends_and_reads_untyped_json_alike_on_both_engines() {
    let (interpreted, interpreted_requests) = run("interpreter");
    assert_eq!(interpreted.trim(), "42 true 42 fragile \"glass\"");
    assert_eq!(interpreted_requests.len(), 2, "{interpreted_requests:?}");
    assert!(
        interpreted_requests[0].starts_with("POST http://api.orders.example/v1/orders ")
            && interpreted_requests[0].ends_with(r#"{"id":7,"items":["tea","cup"],"note":"fragile \"glass\""}"#),
        "the provider receives the JSON itself: {interpreted_requests:?}"
    );
    let (built, built_requests) = run("native");
    assert_eq!(built, interpreted, "a built program answers what the interpreter answers");
    assert_eq!(built_requests, interpreted_requests, "the provider receives the same requests from both engines");
}
