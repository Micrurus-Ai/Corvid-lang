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

mod serve_support;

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
