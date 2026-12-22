//! What the runtime says while it serves a request that succeeds, such as a
//! run it could not send to its collector, reaches the server's log on
//! `corvid serve` and on a built server alike.
//!
//! `corvid serve` runs each request inside its own process and sends each
//! finished run to the collector from there, so the runtime's words go to
//! its log as they are written. A built server runs each request in a
//! runner, which sends its own run as it ends, and reads what the runner
//! writes; it must pass on what it does not read itself, and not only for
//! a request that failed.
//!
//! A collector that cannot be reached is given at most the runtime's
//! connect bound per run, and the runs are sent side by side, so each run
//! it did not take is said within that bound of its request's answer.

mod serve_support;

use std::net::{SocketAddr, TcpListener, TcpStream};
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

/// A collector that takes no connection and refuses none: its backlog is
/// full, so a connect to it waits, as a connect to a closed port does on
/// Windows while it retries. It stays so for as long as it lives.
struct SilentCollector {
    address: SocketAddr,
    _listener: TcpListener,
    _held: Vec<TcpStream>,
}

fn silent_collector() -> SilentCollector {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let mut held = Vec::new();
    // Nothing is accepted, so connections fill the backlog until one waits
    // (or, where a full backlog refuses, is refused).
    while let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(250)) {
        held.push(stream);
        assert!(held.len() < 100_000, "the collector's backlog never filled");
    }
    SilentCollector { address, _listener: listener, _held: held }
}

/// How long the runtime gives a collector to take a connection.
const CONNECT_BOUND: Duration = corvid_runtime::otel_export::COLLECTOR_CONNECT_TIMEOUT;

/// What a slow machine may add to the bound.
const SLACK: Duration = Duration::from_secs(5);

/// How many times `log` says a run was not exported, once it has said so
/// `expected` times or the connect bound and its slack have passed. Each
/// run's export is under way by its request's answer, so each is said
/// within the bound of it.
fn not_exported(log: &Path, expected: usize) -> usize {
    let started = Instant::now();
    loop {
        let said = std::fs::read_to_string(log).unwrap_or_default().matches(NOT_EXPORTED).count();
        if said >= expected || started.elapsed() > CONNECT_BOUND + SLACK {
            return said;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The server of [`BOARD`], `built` or under `corvid serve`, its log
/// written to `log`, its runs sent to a collector that refuses them.
fn board(dir: &Path, built: bool, log: &Path) -> (Guard, u16) {
    board_sending_to(dir, built, log, &format!("http://127.0.0.1:{}", closed_port()))
}

/// [`board`], its runs sent to `collector`.
fn board_sending_to(dir: &Path, built: bool, log: &Path, collector: &str) -> (Guard, u16) {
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
        .env("CORVID_TEST_OTLP_COLLECTOR", collector)
        .stderr(Stdio::from(std::fs::File::create(log).unwrap()));
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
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

/// A collector that neither takes nor refuses a connection holds no
/// request's answer, and every run it did not take is said within the
/// connect bound of its answer, on both servers. Before the bound, a
/// connect waited out the export's ten seconds, and `corvid serve` sent
/// one run after another, so none of six was said within seven seconds.
#[test]
fn a_collector_that_takes_no_connection_holds_no_request_past_the_bound_on_both_servers() {
    const REQUESTS: usize = 6;
    let collector = silent_collector();
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("server.log");
        let (_server, port) = board_sending_to(dir.path(), built, &log, &format!("http://{}", collector.address));
        for n in 0..REQUESTS {
            let body = format!(r#"{{"title":"card {n}"}}"#);
            let asked = Instant::now();
            let (status, _, answer) = serve_support::request(port, "POST", "/cards", &body, &[]).expect("the server answers");
            let took = asked.elapsed();
            assert_eq!((status, answer), (200, serde_json::json!(format!("added card {n}"))), "built: {built}");
            assert!(took < CONNECT_BOUND + SLACK, "built: {built}: request {n} was answered after {took:?}");
        }
        let waited = Instant::now();
        let said = not_exported(&log, REQUESTS);
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        assert_eq!(said, REQUESTS, "built: {built}: each run the collector did not take is said, after {:?}:\n{text}", waited.elapsed());
    }
}
