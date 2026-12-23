//! A body larger than a server reads is answered `413`, and the client
//! gets that answer. A server that answers before the body has arrived and
//! closes the connection with it still arriving cuts the client off: on
//! Windows that close is a reset, which can throw the answer away before
//! the client reads it, and on any system the client's next write fails.
//! So the server reads what is still arriving, up to a bound, and answers.
//!
//! The client here sends a body over the limit in pieces, pausing after the
//! first, as a slow network does; every piece must be taken and the `413`
//! read after.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

const PROGRAM: &str = r#"type Order:
    item: String

server shop:
    route POST "/orders" body Order -> json String:
        return body.item

traces: none
"#;

struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(dir: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port)
}

fn built(dir: &Path) -> Running {
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_support::built_server(dir));
    Running(child, port)
}

/// Send `length` bytes of body in pieces, pausing after the first, and
/// read the answer. Fails on any write the server did not take.
fn send_slowly(port: u16, length: usize) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(stream, "POST /orders HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n").unwrap();
    let piece = vec![b'x'; 64 * 1024];
    let mut sent = 0;
    while sent < length {
        let n = piece.len().min(length - sent);
        stream.write_all(&piece[..n]).unwrap_or_else(|error| panic!("the server stopped taking the body after {sent} of {length} bytes: {error}"));
        sent += n;
        if sent == n {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap_or_else(|error| panic!("the answer was cut off: {error}; read {answer:?}"));
    answer
}

#[test]
fn both_servers_take_a_body_too_large_and_answer_413() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    // Well past the limit, so a server that stops reading at it is caught
    // on every system: a smaller excess fits in the system's buffers.
    let over = corvid_driver::request_limits::REQUEST_BODY_LIMIT_BYTES + 5 * 1024 * 1024;
    for (name, server) in [("corvid serve", serve(dir.path())), ("the built server", built(dir.path()))] {
        let answer = send_slowly(server.1, over);
        assert!(answer.starts_with("HTTP/1.1 413"), "{name}: {answer}");
    }
}
