//! A request whose caller a `requires` refuses leaves the same record on
//! both servers (readiness item 403). On a built server the refusal comes
//! after the request's runtime has opened its trace but before the run is
//! announced, so it could leave a trace file with no request in it, where
//! `corvid serve` leaves none.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

agent main() -> String:
    return "board"
"#;

struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path, traces: &Path) -> &'a mut Command {
    command
        .stderr(Stdio::null())
        .env("CORVID_TEST_TRACE_DIR", traces)
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

/// The program on `corvid serve`, or built and started when `built`.
fn start(dir: &Path, data: &Path, traces: &Path, built: bool) -> Running {
    let mut command = if built {
        serve_support::built_server(dir)
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
        command
    };
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data, traces));
    Running(child, port)
}

/// The action called with nobody signed in; the response's status line.
fn call_signed_out(port: u16) -> String {
    let body = r#"{"card":3}"#;
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(
        stream,
        "POST /actions/hide_card HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    raw.lines().next().unwrap_or_default().to_string()
}

/// Each trace the server left, as whether it records a request.
fn traces_left(traces: &Path) -> Vec<bool> {
    let Ok(entries) = std::fs::read_dir(traces) else { return Vec::new() };
    let mut left: Vec<bool> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default().contains("route.request"))
        .collect();
    left.sort();
    left
}

#[test]
fn a_refused_caller_leaves_the_same_trace_on_both_servers() {
    let mut seen = Vec::new();
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
        let data = dir.path().join("data");
        let traces = dir.path().join("traces");
        let server = start(dir.path(), &data, &traces, built);
        let status = call_signed_out(server.1);
        assert!(status.contains(" 401"), "{status}");
        // The runner ends before the server answers, so its trace is
        // complete by now.
        drop(server);
        seen.push((status, traces_left(&traces)));
    }
    assert_eq!(seen[0], seen[1], "corvid serve, then the built server: the status and the traces each left");
    assert!(seen[0].1.iter().all(|records_a_request| *records_a_request), "no trace without its request: {seen:?}");
}
