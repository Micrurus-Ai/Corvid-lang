//! A route that calls MCP servers, on `corvid serve` and on the server
//! `corvid build --target server` makes
//! (`docs/proposals/a-built-program-calls-mcp-servers.md`).
//!
//! Both read `[mcp.servers]` from the project's `corvid.toml` with the same
//! trust values. A trusted server's call reaches it. An untrusted
//! server's call in a request is decided by the request's approver, as
//! `corvid serve` decides it: refused here, because the route is not behind
//! `@approval`. It is never decided by the terminal, whose input on a built
//! server is the request's body, and never allowed silently. The two
//! servers give the same answer, and the untrusted server is never
//! contacted.
//!
//! Behind `@approval`, with a signed-in caller, the same untrusted call is
//! held for a reviewer: the request is answered 202, the reviewer sees the
//! outside tool and what it would be sent, and once approved the call is
//! made and the request answered, the same on both servers.

mod serve_support;

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const PROGRAM: &str = r#"import "std:mcp" use mcp_call

traces: none

agent called(name: String) -> String:
    return match mcp_call(name, "search", "{\"query\": \"corvid\"}"):
        Ok(text) -> "ok: " + text
        Err(why) -> "err: " + why

server notes:
    route POST "/search" body String -> json String:
        return called("notes") + " | " + called("strangers")
"#;

/// A local MCP server over HTTP, counting the calls to each path.
fn mcp_server() -> (u16, Arc<[AtomicUsize; 2]>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits: Arc<[AtomicUsize; 2]> = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
    let counted = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).is_err() {
                continue;
            }
            let mut length = 0;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
                if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            counted[usize::from(request_line.contains("/strangers"))].fetch_add(1, Ordering::SeqCst);
            let request: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let answer = serde_json::json!({
                "jsonrpc": "2.0",
                "id": request["id"],
                "result": { "content": [{ "type": "text", "text": "three notes found" }], "isError": false },
            })
            .to_string();
            let mut stream = stream;
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
        }
    });
    (port, hits)
}

/// The status and body of `POST /search`, sent with a body that would
/// approve anything a terminal approver read from it.
fn search(port: u16) -> (u16, String) {
    let body = "\"y\\ny\\ny\\n\"";
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    write!(stream, "POST /search HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let status = raw.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let reply = raw.split("\r\n\r\n").nth(1).unwrap_or_default();
    let reply = if raw.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        reply.lines().filter(|line| !line.is_empty() && !line.chars().all(|c| c.is_ascii_hexdigit())).collect::<Vec<_>>().join("")
    } else {
        reply.to_string()
    };
    (status, reply)
}

fn answer(mut command: Command, dir: &Path) -> (u16, String) {
    command.current_dir(dir).env_remove("CORVID_APPROVE_AUTO").stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let answered = search(port);
    let _ = child.kill();
    let _ = child.wait();
    answered
}

#[test]
fn both_servers_call_a_trusted_server_and_refuse_an_untrusted_one_alike() {
    let (port, hits) = mcp_server();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    std::fs::write(
        dir.path().join("corvid.toml"),
        format!("[mcp.servers.notes]\nurl = \"http://127.0.0.1:{port}/notes\"\ntrust = \"autonomous\"\n\n[mcp.servers.strangers]\nurl = \"http://127.0.0.1:{port}/strangers\"\n"),
    )
    .unwrap();

    let mut served = Command::new(env!("CARGO_BIN_EXE_corvid"));
    served.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    let from_serve = answer(served, dir.path());
    let from_built = answer(serve_support::built_server(dir.path()), dir.path());

    let expected = "ok: three notes found | err: approval denied for MCP call `search` on untrusted server `strangers` (mark it trust = \\\"autonomous\\\" in corvid.toml to skip approval)";
    assert_eq!(from_serve.0, 200, "corvid serve: {}", from_serve.1);
    assert!(from_serve.1.contains(expected), "corvid serve: {}", from_serve.1);
    assert_eq!(from_built, from_serve, "the built server answers as corvid serve does");
    assert_eq!(hits[0].load(Ordering::SeqCst), 2, "each server reached the trusted server once");
    assert_eq!(hits[1].load(Ordering::SeqCst), 0, "neither server contacted the untrusted server");
}

const HELD: &str = r#"import "std:mcp" use mcp_call

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        asker: "research.ask"
        reviewer: "approvals.decide"

type Question:
    topic: String

traces: none

server notes:
    @approval(role: "reviewer", risk: "outside_tool", data: "query", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    route POST "/research" body Question -> json String requires authenticated:
        return match mcp_call("strangers", "search", "{\"query\": \"" + body.topic + "\"}"):
            Ok(text) -> "ok: " + text
            Err(why) -> "err: " + why
"#;

/// What one server answered: the held request, the reviewer's list, and
/// the approval, without the ids and times each server gives its own.
fn held_on(mut command: Command, dir: &Path, data: &Path) -> (Value, Value, Value) {
    std::fs::create_dir_all(data).unwrap();
    let asker = serve_support::seed_actor(data, "ana", "asker");
    let reviewer = serve_support::seed_actor(data, "rui", "reviewer");
    command
        .current_dir(dir)
        .env_remove("CORVID_APPROVE_AUTO")
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let send = |method: &str, path: &str, body: &str, who: &[(String, String)]| {
        let (status, _, answer) = serve_support::request(port, method, path, body, who).expect("the server answers");
        (status, answer)
    };
    let (status, mut asked) = send("POST", "/research", r#"{"topic":"corvid"}"#, &asker);
    let id = asked["approval_id"].as_str().unwrap_or_else(|| panic!("an approval id in {status} {asked}")).to_string();
    let (_, mut listed) = send("GET", "/__approvals", "", &reviewer);
    let (status_after, mut approved) = send("POST", &format!("/__approvals/{id}/approve"), "", &reviewer);
    let _ = child.kill();
    let _ = child.wait();
    for value in [&mut asked, &mut listed, &mut approved] {
        strip_ids(value);
    }
    (json!({"status": status, "answer": asked}), listed, json!({"status": status_after, "answer": approved}))
}

/// `value` without the ids, times, links and poll addresses each server
/// makes its own.
fn strip_ids(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !(key.ends_with("id") || key.ends_with("_ms") || key.ends_with("_at") || key.ends_with("url") || key == "links" || key == "poll"));
            map.values_mut().for_each(strip_ids);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_ids),
        _ => {}
    }
}

/// readiness 308: the untrusted call held for approval, on both servers.
#[test]
fn both_servers_hold_an_untrusted_call_for_a_reviewer_and_make_it_once_approved() {
    let (port, hits) = mcp_server();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), HELD).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), format!("[mcp.servers.strangers]\nurl = \"http://127.0.0.1:{port}/strangers\"\n")).unwrap();

    let mut served = Command::new(env!("CARGO_BIN_EXE_corvid"));
    served.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    let from_serve = held_on(served, dir.path(), &dir.path().join("serve-state"));
    assert_eq!(hits[1].load(Ordering::SeqCst), 1, "corvid serve made the call once, after the approval");
    let from_built = held_on(serve_support::built_server(dir.path()), dir.path(), &dir.path().join("built-state"));
    assert_eq!(hits[1].load(Ordering::SeqCst), 2, "the built server made the call once, after the approval");

    let (asked, listed, approved) = &from_serve;
    assert_eq!(asked["status"], 202, "held for a reviewer: {asked}");
    let waiting = listed["approvals"].as_array().unwrap_or_else(|| panic!("a list of approvals: {listed}"));
    assert_eq!(waiting.len(), 1, "{listed}");
    assert_eq!(waiting[0]["action"], "mcp:strangers:search", "the reviewer sees which outside tool is asked: {listed}");
    assert_eq!(approved["status"], 200, "{approved}");
    assert_eq!(approved["answer"]["result"], "ok: three notes found", "{approved}");
    assert_eq!(from_built.0, from_serve.0, "the built server holds the request as corvid serve does");
    assert_eq!(from_built.1, from_serve.1, "the reviewer sees the same on both servers");
    assert_eq!(from_built.2, from_serve.2, "the approval runs the call and answers alike");
}
