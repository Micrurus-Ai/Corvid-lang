//! What the runtime says while it serves a request that succeeds, such as a
//! run it could not send to its collector, reaches the server's log on
//! `corvid serve` and on a built server alike.
//!
//! `corvid serve` runs each request in its own process, so the runtime's
//! words go to its log as they are written. A built server runs each
//! request in a runner and reads what the runner writes; it must pass on
//! what it does not read itself, and not only for a request that failed.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const BOARD: &str = r#"type Card:
    title: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours
    export: otlp(env("CORVID_TEST_OTLP_COLLECTOR"))

server board:
    route POST "/cards" body Card -> json String:
        return "added " + body.title
"#;

/// The words the runtime writes when a run cannot reach its collector.
const NOT_EXPORTED: &str = "could not export the run";

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A port nothing listens on: a collector there refuses every run at once.
fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.local_addr().unwrap().port()
}

/// The server of [`BOARD`], `built` or under `corvid serve`, its log
/// written to `log`, its runs sent to a collector that refuses them.
fn board(dir: &Path, built: bool, log: &Path) -> (Guard, u16) {
    std::fs::write(dir.join("main.cor"), BOARD).unwrap();
    let mut command = if built {
        serve_support::built_server(dir)
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
        command
    };
    command
        .env("CORVID_TEST_TRACE_DIR", dir.join("runs"))
        .env("CORVID_TEST_OTLP_COLLECTOR", format!("http://127.0.0.1:{}", closed_port()))
        .stderr(Stdio::from(std::fs::File::create(log).unwrap()));
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

/// How many times `log` says a run was not exported, once it has said so
/// `expected` times or ten seconds have passed.
fn not_exported(log: &Path, expected: usize) -> usize {
    let started = Instant::now();
    loop {
        let said = std::fs::read_to_string(log).unwrap_or_default().matches(NOT_EXPORTED).count();
        if said >= expected || started.elapsed() > Duration::from_secs(10) {
            return said;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Each request answers, and each run its collector refused is said once
/// in the server's log, on both servers.
#[test]
fn a_run_that_could_not_be_exported_is_logged_for_every_request_on_both_servers() {
    const REQUESTS: usize = 6;
    let mut logged = Vec::new();
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("server.log");
        let (_server, port) = board(dir.path(), built, &log);
        for n in 0..REQUESTS {
            let body = format!(r#"{{"title":"card {n}"}}"#);
            let (status, _, answer) = serve_support::request(port, "POST", "/cards", &body, &[]).expect("the server answers");
            assert_eq!((status, answer), (200, serde_json::json!(format!("added card {n}"))), "built: {built}");
        }
        let said = not_exported(&log, REQUESTS);
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        assert_eq!(said, REQUESTS, "built: {built}: each refused run is said once in the log:\n{text}");
        logged.push(said);
    }
    assert_eq!(logged[0], logged[1], "both servers say the same");
}
