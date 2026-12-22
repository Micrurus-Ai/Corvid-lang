//! `body Bytes` on both servers: `corvid serve` and the server `corvid build
//! --target server` makes hand the handler the request's bytes exactly as
//! they arrived, whatever their media type, and answer alike. The bodies
//! include bytes that are not UTF-8, an empty body, and JSON sent as JSON,
//! which a `Bytes` body takes as bytes and does not parse.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = r#"traces: none

server files:
    route POST "/digest" body Bytes -> json String:
        return body.length().to_string() + " " + body.sha256().to_hex()
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(mut command: Command) -> (Running, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::inherit()));
    (Running(child), port)
}

fn served(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir);
    command
}

/// The status and body of a `POST /digest` of `body` sent as `media_type`.
fn post(port: u16, media_type: &str, body: &[u8]) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let head = format!("POST /digest HTTP/1.1\r\nHost: localhost\r\nContent-Type: {media_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let raw = String::from_utf8_lossy(&raw).to_string();
    let status = raw.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let reply = raw.split("\r\n\r\n").nth(1).unwrap_or_default();
    let reply = if raw.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        reply.lines().filter(|line| !line.is_empty() && !line.chars().all(|c| c.is_ascii_hexdigit())).collect::<Vec<_>>().join("")
    } else {
        reply.to_string()
    };
    (status, reply)
}

fn answers(port: u16) -> Vec<(u16, String)> {
    let not_utf8: &[u8] = &[0xff, 0x00, 0xfe, 0x80, b'\n', 0x7f];
    vec![
        post(port, "application/octet-stream", not_utf8),
        post(port, "application/json", br#"{"id": 1, "extra": [1, 2]}"#),
        post(port, "text/plain", b""),
        post(port, "image/png", &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
    ]
}

#[test]
fn both_servers_hand_the_handler_the_bytes_that_arrived() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve, serve_port) = start(served(dir.path()));
    let from_serve = answers(serve_port);
    drop(serve);
    let (built, built_port) = start(serve_support::built_server(dir.path()));
    let from_built = answers(built_port);
    drop(built);

    // Six bytes that are not UTF-8, their length and SHA-256.
    assert_eq!(from_serve[0].0, 200, "corvid serve: {:?}", from_serve[0]);
    assert!(from_serve[0].1.starts_with("\"6 "), "corvid serve: {:?}", from_serve[0]);
    assert_eq!(from_serve[2], (200, "\"0 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\"".to_string()), "an empty body");
    assert_eq!(from_built, from_serve, "the built server hands its handler the same bytes");
}
