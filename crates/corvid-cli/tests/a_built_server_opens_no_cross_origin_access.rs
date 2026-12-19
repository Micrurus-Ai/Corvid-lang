//! A cross-origin policy is declared in source or it is absent. Corvid
//! source declares none today, so neither `corvid serve` nor a built server
//! may let another origin read its answers: no `access-control-*` header
//! on a request from another origin or on its preflight, and no header
//! claiming checks the program never asked for.

mod serve_support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const NOTES: &str = r#"traces: none

server notes:
    route GET "/notes" -> json String:
        return "kept"
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    command
}

fn start_built(dir: &Path) -> (Guard, u16) {
    let out = corvid().args(["build", "main.cor", "--target=server"]).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "build: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let binary = dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" });
    let child = Command::new(binary).env("CORVID_PORT", "0").current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let mut child = Guard(child);
    let mut reader = BufReader::new(child.0.stdout.take().unwrap());
    let mut line = String::new();
    let start = Instant::now();
    while line.is_empty() && start.elapsed() < Duration::from_secs(20) {
        reader.read_line(&mut line).unwrap();
    }
    let port = line.trim().rsplit(':').next().and_then(|port| port.parse().ok()).unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}"));
    (child, port)
}

fn start_served(dir: &Path) -> (Guard, u16) {
    let mut command = corvid();
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

/// The headers of the answer to `method /notes` from another origin,
/// lowercased.
fn headers(port: u16, method: &str, extra: &str) -> Vec<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(stream, "{method} /notes HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://other.example\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let head = raw.split("\r\n\r\n").next().unwrap_or_default();
    head.lines().skip(1).map(str::to_ascii_lowercase).collect()
}

/// The headers that would open the program to another origin, or claim a
/// check nobody declared.
fn undeclared(port: u16) -> Vec<String> {
    let preflight = "Access-Control-Request-Method: GET\r\nAccess-Control-Request-Headers: content-type\r\n";
    [headers(port, "GET", ""), headers(port, "OPTIONS", preflight)]
        .concat()
        .into_iter()
        .filter(|line| line.starts_with("access-control-") || line.starts_with("x-corvid-middleware") || line.starts_with("x-corvid-effect-policy"))
        .collect()
}

#[test]
fn neither_server_lets_another_origin_read_its_answers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTES).unwrap();
    let (_served, served_port) = start_served(dir.path());
    let (_built, built_port) = start_built(dir.path());
    assert_eq!(undeclared(served_port), Vec::<String>::new(), "corvid serve");
    assert_eq!(undeclared(built_port), Vec::<String>::new(), "the built server");
}
