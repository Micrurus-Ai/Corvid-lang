//! How long a client may take to send its request
//! (docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md).
//! A head must arrive within its bound of its first byte; a new connection
//! that sends nothing, and a kept-alive one that waits too long, are
//! closed; a body that stalls or trickles is answered `408`, and so is an
//! upload that stalls, whose runner is stopped before it runs the route. An idle
//! kept-alive connection is not cut at the head's bound.
//!
//! One program and one set of expectations, held to each server in
//! [`servers`]. The test switch makes each of the bounds' seconds 100
//! milliseconds: the head and each body wait 3 seconds, a kept-alive
//! connection 7.5.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"type Note:
    text: String

traces: none

server desk:
    timeout: 30s

    route GET "/n" -> json Int:
        return 7

    route POST "/notes" body Note -> json String:
        return body.text

    @upload(max_mb: 8, mime: "text/plain")
    route POST "/files" body Upload<Text> -> json Int:
        return body.size()
"#;

/// The one shape of a failure, as both servers write it (keys in sorted
/// order).
const SLOW_BODY: &str = r#"{"detail":"the request's body arrived too slowly to be read","error":"request_body_timeout"}"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Server {
    Built,
}

/// The servers every test runs on.
fn servers() -> Vec<Server> {
    vec![Server::Built]
}

struct Desk {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Desk {
    fn open(server: Server) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
        let mut command: Command = match server {
            Server::Built => serve_support::built_server(dir.path()),
        };
        command.env(corvid_driver::request_limits::TEST_READ_LIMIT_ENV, "100");
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Desk { child, port, _dir: dir }
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        stream
    }
}

/// Everything the server sends until it closes the connection, or until
/// an answer with a body of its stated length has arrived.
fn answer(stream: &mut TcpStream) -> String {
    let mut got = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => got.extend_from_slice(&chunk[..read]),
        }
        let text = String::from_utf8_lossy(&got);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|n| n.trim().parse::<usize>().unwrap_or(0)));
            if length.is_some_and(|length| body.len() >= length) {
                break;
            }
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

/// Whether the server closed `stream` without answering, and how long it
/// took.
fn closed_unanswered(stream: &mut TcpStream) -> (bool, Duration) {
    let began = Instant::now();
    let mut chunk = [0u8; 64];
    let unanswered = match stream.read(&mut chunk) {
        Ok(0) => true,
        Ok(_) => false,
        Err(error) => error.kind() == std::io::ErrorKind::ConnectionReset,
    };
    (unanswered, began.elapsed())
}

const GET: &[u8] = b"GET /n HTTP/1.1\r\nhost: x\r\n\r\n";

#[test]
fn a_head_sent_too_slowly_is_closed_unanswered() {
    for server in servers() {
        let desk = Desk::open(server);
        let mut slow = desk.connect();
        slow.write_all(b"GET /n HTTP/1.1\r\nhost: x\r\n").unwrap();
        let (unanswered, took) = closed_unanswered(&mut slow);
        assert!(unanswered, "{server:?}: a slow head was answered");
        assert!(took >= Duration::from_millis(2_500) && took < Duration::from_secs(6), "{server:?}: closed after {took:?}");

        let mut silent = desk.connect();
        let (unanswered, took) = closed_unanswered(&mut silent);
        assert!(unanswered && took < Duration::from_secs(6), "{server:?}: a connection that sent nothing stayed open {took:?}");
    }
}

/// An idle kept-alive connection outlives the head's bound, and its next
/// request is answered: a load balancer that reuses it is never cut.
#[test]
fn an_idle_kept_alive_connection_outlives_the_head_bound() {
    for server in servers() {
        let desk = Desk::open(server);
        let mut stream = desk.connect();
        stream.write_all(GET).unwrap();
        let first = answer(&mut stream);
        assert!(first.starts_with("HTTP/1.1 200") && first.ends_with("7"), "{server:?}: {first}");
        std::thread::sleep(Duration::from_secs(5));
        stream.write_all(GET).unwrap();
        let second = answer(&mut stream);
        assert!(second.starts_with("HTTP/1.1 200") && second.ends_with("7"), "{server:?}: the kept-alive connection was cut: {second:?}");
        // Past the kept-alive bound, it is closed.
        let (unanswered, took) = closed_unanswered(&mut stream);
        assert!(unanswered && took >= Duration::from_secs(6) && took < Duration::from_secs(10), "{server:?}: an idle connection closed after {took:?}");
    }
}

#[test]
fn a_body_that_stalls_or_trickles_is_answered_408() {
    for server in servers() {
        let desk = Desk::open(server);
        let head = |length: usize| format!("POST /notes HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: {length}\r\n\r\n");

        let mut stalled = desk.connect();
        stalled.write_all(format!("{}{{\"te", head(40)).as_bytes()).unwrap();
        let began = Instant::now();
        let said = answer(&mut stalled);
        assert!(said.starts_with("HTTP/1.1 408") && said.ends_with(SLOW_BODY), "{server:?}: a stalled body: {said}");
        assert!(began.elapsed() < Duration::from_secs(6), "{server:?}: answered after {:?}", began.elapsed());

        // One byte at a time, each inside the longest wait, far below the
        // floor on speed.
        let mut trickle = desk.connect();
        trickle.write_all(head(400).as_bytes()).unwrap();
        let writer = {
            let mut writer = trickle.try_clone().unwrap();
            std::thread::spawn(move || {
                for _ in 0..8 {
                    if writer.write_all(b" ").is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(1_000));
                }
            })
        };
        let said = answer(&mut trickle);
        assert!(said.starts_with("HTTP/1.1 408") && said.ends_with(SLOW_BODY), "{server:?}: a trickling body: {said}");
        let _ = writer.join();

        // A body sent at once is read as always.
        let mut whole = desk.connect();
        let note = r#"{"text":"kept"}"#;
        whole.write_all(format!("{}{note}", head(note.len())).as_bytes()).unwrap();
        let said = answer(&mut whole);
        assert!(said.starts_with("HTTP/1.1 200") && said.ends_with("\"kept\""), "{server:?}: {said}");
    }
}

/// An upload stalls part way: its runner is stopped, and the request is
/// answered `408`; one sent at once is read as always.
#[test]
fn an_upload_that_stalls_is_answered_408() {
    const BOUNDARY: &str = "----corvidboundarySlowUpload";
    let part = |text: &str| format!("--{BOUNDARY}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\ncontent-type: text/plain\r\n\r\n{text}\r\n--{BOUNDARY}--\r\n");
    let head = |length: usize| format!("POST /files HTTP/1.1\r\nhost: x\r\ncontent-type: multipart/form-data; boundary={BOUNDARY}\r\ncontent-length: {length}\r\n\r\n");
    for server in servers() {
        let desk = Desk::open(server);
        let whole = part("hello");
        let mut stalled = desk.connect();
        stalled.write_all(format!("{}{}", head(whole.len()), &whole[..whole.len() / 2]).as_bytes()).unwrap();
        let began = Instant::now();
        let said = answer(&mut stalled);
        assert!(said.starts_with("HTTP/1.1 408") && said.ends_with(SLOW_BODY), "{server:?}: a stalled upload: {said}");
        assert!(began.elapsed() < Duration::from_secs(6), "{server:?}: answered after {:?}", began.elapsed());

        let mut sent = desk.connect();
        sent.write_all(format!("{}{whole}", head(whole.len())).as_bytes()).unwrap();
        let said = answer(&mut sent);
        assert!(said.starts_with("HTTP/1.1 200") && said.ends_with("5"), "{server:?}: {said}");
    }
}

/// What the server answers a slow body is what its description says, on
/// each route and action that takes a body, and on none that does not.
#[test]
fn the_description_lists_the_answer_to_a_slow_body() {
    for server in servers() {
        let desk = Desk::open(server);
        let mut stream = desk.connect();
        stream.write_all(b"GET /openapi.json HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").unwrap();
        let said = answer(&mut stream);
        let (_, body) = said.split_once("\r\n\r\n").unwrap_or_else(|| panic!("{server:?}: {said}"));
        let openapi: serde_json::Value = serde_json::from_str(body).unwrap_or_else(|error| panic!("{server:?}: {error}: {body}"));
        let answered: serde_json::Value = serde_json::from_str(SLOW_BODY).unwrap();
        for (path, method) in [("/notes", "post"), ("/files", "post")] {
            let listed = &openapi["paths"][path][method]["responses"]["408"]["content"]["application/json"]["example"];
            assert_eq!(listed, &answered, "{server:?}: {path}");
        }
        assert!(openapi["paths"]["/n"]["get"]["responses"].get("408").is_none(), "{server:?}: a route with no body lists no 408");
    }
}

/// A server not built for tests refuses to start with the test switch set.
#[test]
fn the_switch_is_refused_outside_tests() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "main.cor", "--target=server"])
        .current_dir(dir.path())
        .env("CORVID_SERVER_BUILD_CACHE", serve_support::shared_server_build_folder())
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let started = Command::new(dir.path().join("target").join("server").join(format!("main_server{}", std::env::consts::EXE_SUFFIX)))
        .env("CORVID_PORT", "0")
        .env(corvid_driver::request_limits::TEST_READ_LIMIT_ENV, "100")
        .current_dir(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&started.stderr);
    assert!(!started.status.success() && said.contains("only a server built for tests reads it"), "{said}");
}
