//! A request whose body stops before all of it arrived runs no handler, on
//! `corvid serve` and on a built server, whatever length it declared.
//!
//! A client that declares a length and closes its side early has sent part
//! of a body. `corvid serve` reads a body declared over its limit apart, to
//! answer it `413`, and handed the route the part that came as if it were
//! the whole: a `Bytes` body ran its handler on it, which wrote a row.

mod serve_support;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = r#"database store:
    engine: sqlite
    location: "store.sqlite"

table Received:
    key id: Int numbered
    size: Int

traces: none

server files:
    route POST "/files" body Bytes -> json Int:
        kept = Received.add(body.length())
        return kept.size

    route GET "/files" -> json Int:
        return Received.all().count()
"#;

struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(mut command: Command) -> Running {
    let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::inherit()));
    Running(child, port)
}

fn corvid(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(dir);
    command
}

/// Declare `declared` bytes, send `sent`, close the sending side when that
/// is not all of them, and wait
/// for the server to be done with the request.
fn send(port: u16, declared: usize, sent: usize) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(stream, "POST /files HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/octet-stream\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n").unwrap();
    stream.write_all(&vec![b'x'; sent]).unwrap();
    if sent < declared {
        stream.shutdown(Shutdown::Write).unwrap();
    }
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    String::from_utf8_lossy(&answer).to_string()
}

#[test]
fn a_handler_never_runs_on_part_of_a_body() {
    let over = corvid_driver::request_limits::REQUEST_BODY_LIMIT_BYTES + 1024 * 1024;
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
        for args in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--database", "store.sqlite"]] {
            let made = corvid(dir.path(), args).output().unwrap();
            assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        }
        let server = start(if built { serve_support::built_server(dir.path()) } else { corvid(dir.path(), &["serve", "main.cor", "--listen", "127.0.0.1:0"]) });
        let received = || serve_support::request(server.1, "GET", "/files", "", &[]).expect("the server answers").2;
        for declared in [100, over] {
            let answer = send(server.1, declared, 10);
            // Time for a handler that was started to have written its row.
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(received(), serde_json::json!(0), "built: {built}, {declared} declared, 10 sent: {answer}");
            assert!(!answer.starts_with("HTTP/1.1 200"), "built: {built}, {declared} declared: {answer}");
        }
        let whole = send(server.1, 10, 10);
        assert!(whole.starts_with("HTTP/1.1 200"), "built: {built}: {whole}");
        assert_eq!(received(), serde_json::json!(1), "a whole body is received");
    }
}
