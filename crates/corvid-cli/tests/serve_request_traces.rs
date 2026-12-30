//! Lineage L3b through a real `corvid serve`: a program that declares
//! `traces: location, keep` records each request as its own run, returns
//! the run id in `Corvid-Run`, and roots the run's lineage at the route.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct ServedApp {
    child: Child,
    port: u16,
    traces: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

impl Drop for ServedApp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const PROGRAM: &str = r#"type Card:
    title: String

action rename(card: Int, title: String) -> String requires anyone:
    return "card " + card.to_string() + " is now " + title

agent turning_after_one() -> Stream<Int>:
    yield 1
    turns = 0
    while turns >= 0:
        turns = turns + 1

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server board:
    route POST "/cards" body Card -> json String:
        return "added " + body.title

    route GET "/stalled" -> json Stream<Int>:
        timeout: 1s
        return turning_after_one()
"#;

fn corvid() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

fn serve() -> ServedApp {
    serve_with(false)
}

/// The program under `corvid serve`, or, when `built`, built with `corvid
/// build --target=server` and started.
fn serve_with(built: bool) -> ServedApp {
    let dir = tempfile::tempdir().unwrap();
    let traces = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, PROGRAM).unwrap();
    let mut command = if built {
        serve_support::built_server(dir.path())
    } else {
        let mut command = Command::new(corvid());
        command.args(["serve", src.to_str().unwrap(), "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        command
    };
    // A directory that does not exist yet, so the server must create it,
    // privately.
    let (child, port) = serve_support::serve_on_its_own_port(command.env("CORVID_TEST_TRACE_DIR", traces.path().join("runs")));
    ServedApp { child, port, traces, _dir: dir }
}

/// POST `body` to `/cards`; the response's status line and headers.
fn add_card(app: &ServedApp, body: &str) -> String {
    post(app, "/cards", body)
}

/// POST `body` to `path`; the whole response.
fn post(app: &ServedApp, path: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", app.port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    raw
}

fn run_header(response: &str) -> Option<String> {
    response
        .lines()
        .find_map(|line| line.to_ascii_lowercase().strip_prefix("corvid-run:").map(|_| line[11..].trim().to_string()))
}

#[test]
fn each_request_is_its_own_run_named_in_the_response_and_rooted_at_its_route() {
    let app = serve();
    let first = add_card(&app, r#"{"title":"Ship it"}"#);
    assert!(first.starts_with("HTTP/1.1 200"), "{first}");
    let run = run_header(&first).unwrap_or_else(|| panic!("no Corvid-Run header:\n{first}"));
    let second = run_header(&add_card(&app, r#"{"title":"Again"}"#)).unwrap();
    assert_ne!(run, second, "each request is a run of its own");

    let trace_path = app.traces.path().join("runs").join(format!("{run}.jsonl"));
    let trace = std::fs::read_to_string(&trace_path).unwrap_or_else(|e| panic!("{}: {e}", trace_path.display()));
    assert!(trace.contains("route.request") && trace.contains("/cards"), "the run names its route:\n{trace}");
    assert!(trace.contains("Ship it") && !trace.contains("Again"), "the run holds only its own request");

    let lineage = Command::new(corvid()).args(["trace", "lineage", trace_path.to_str().unwrap()]).output().unwrap();
    let tree = String::from_utf8_lossy(&lineage.stdout);
    assert!(tree.contains("POST /cards"), "the lineage is rooted at the route:\n{tree}");
}

/// A request's trace names the program it is a run of, as a trace made by
/// `corvid run` does, so it replays without `--source`, on both servers.
/// It used to name none, and every replay of a served request had to be
/// told the program; a built server's still named none.
#[test]
fn a_requests_trace_replays_without_being_told_its_program() {
    for built in [false, true] {
        a_requests_trace_names_its_program(built);
    }
}

fn a_requests_trace_names_its_program(built: bool) {
    let app = serve_with(built);
    let response = post(&app, "/actions/rename", r#"{"card":3,"title":"Ship it"}"#);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let run = run_header(&response).unwrap_or_else(|| panic!("no Corvid-Run header:\n{response}"));
    let trace_path = app.traces.path().join("runs").join(format!("{run}.jsonl"));
    let trace = std::fs::read_to_string(&trace_path).unwrap();
    let header: serde_json::Value = serde_json::from_str(trace.lines().next().unwrap()).unwrap();
    // The way from the traces directory to the program, as `corvid run`
    // writes it: no path of this machine while the two share a root.
    let named = header["source_path"].as_str().unwrap_or_else(|| panic!("built: {built}; the header names no program: {header}"));
    assert!(named.starts_with("..") && named.ends_with("/main.cor"), "built: {built}; {header}");

    // From somewhere that is neither the project nor the traces.
    let elsewhere = tempfile::tempdir().unwrap();
    let replayed = Command::new(corvid()).args(["replay", trace_path.to_str().unwrap()]).current_dir(elsewhere.path()).env_remove("CORVID_MODEL").output().unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&replayed.stdout), String::from_utf8_lossy(&replayed.stderr));
    assert!(replayed.status.success(), "built: {built}; {stderr}");
    assert!(stdout.contains("replay completed") && stdout.contains("card 3 is now Ship it"), "built: {built}; the same answer: {stdout}");
}

#[cfg(unix)]
#[test]
fn the_traces_directory_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let app = serve();
    let mode = std::fs::metadata(app.traces.path().join("runs")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

/// A local OTLP/HTTP collector: answers every POST with 200 and sends the
/// request line and body of each to `seen`.
fn collector() -> (u16, std::sync::mpsc::Receiver<(String, String)>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (seen, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            std::io::BufRead::read_line(&mut reader, &mut request_line).unwrap_or(0);
            let mut length = 0usize;
            // The request line, then each header lower-cased, one a line.
            let mut head = request_line.trim().to_string();
            loop {
                let mut header = String::new();
                if std::io::BufRead::read_line(&mut reader, &mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
                head.push('\n');
                head.push_str(header.trim().to_ascii_lowercase().as_str());
                if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; length];
            let _ = reader.read_exact(&mut body);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
            let _ = seen.send((head, String::from_utf8_lossy(&body).into_owned()));
        }
    });
    (port, received)
}

/// `corvid serve` of the program that exports its runs to the collector
/// `CORVID_TEST_OTLP_L4` names, on a port it binds itself, with the
/// directories it uses. `auth` is written after the address, as
/// `, auth: ...`, and the secret `CORVID_TEST_COLLECTOR_KEY` is set to
/// `secret` when given.
fn exporting_command(collector_env: Option<&str>, auth: &str, secret: Option<&str>) -> (Command, tempfile::TempDir, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let traces = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    let program = PROGRAM.replace(
        "    keep: 720 hours\n",
        &format!("    keep: 720 hours\n    export: otlp(env(\"CORVID_TEST_OTLP_L4\"){auth})\n"),
    );
    std::fs::write(&src, program).unwrap();
    let mut command = Command::new(corvid());
    command
        .args(["serve", src.to_str().unwrap(), "--listen", "127.0.0.1:0"])
        .env("CORVID_TEST_TRACE_DIR", traces.path().join("runs"))
        .env_remove("CORVID_TEST_OTLP_L4")
        .env_remove("CORVID_TEST_COLLECTOR_KEY")
        .current_dir(dir.path())
        .stderr(Stdio::piped());
    if let Some(address) = collector_env {
        command.env("CORVID_TEST_OTLP_L4", address);
    }
    if let Some(secret) = secret {
        command.env("CORVID_TEST_COLLECTOR_KEY", secret);
    }
    (command, dir, traces)
}

/// Serve the exporting program, sending its runs to `collector`.
fn serve_exporting(collector: &str) -> ServedApp {
    serve_exporting_with(collector, "", None)
}

/// [`serve_exporting`] with `auth` and `secret` as [`exporting_command`]
/// takes them.
fn serve_exporting_with(collector: &str, auth: &str, secret: Option<&str>) -> ServedApp {
    let (mut command, dir, traces) = exporting_command(Some(collector), auth, secret);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    ServedApp { child, port, traces, _dir: dir }
}

/// Start the exporting program, which must stop before it serves; what it
/// printed to stderr.
fn refused_to_serve_exporting(collector_env: Option<&str>, auth: &str, secret: Option<&str>) -> String {
    let (mut command, _dir, _traces) = exporting_command(collector_env, auth, secret);
    let mut child = command.stdout(Stdio::null()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server must not start");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut stderr = String::new();
    child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    stderr
}

/// Lineage L4: `export: otlp(env(...))` sends each finished request's run
/// to the collector the variable names, rooted at its route.
#[test]
fn each_finished_run_is_sent_to_the_declared_collector() {
    let (collector_port, received) = collector();
    let app = serve_exporting(&format!("http://127.0.0.1:{collector_port}"));
    let response = add_card(&app, r#"{"title":"Ship it"}"#);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let (line, body) = received.recv_timeout(Duration::from_secs(30)).expect("the collector receives the run");
    assert!(line.starts_with("POST /v1/traces"), "{line}");
    assert!(body.contains("/cards"), "the exported run names its route: {body}");
}

/// A streamed answer's run ends with the stream, so it is sent then, whole:
/// this one says it failed, which is only known once the stream ran past
/// its limit. It used to be sent as the stream started, without its end.
#[test]
fn a_streams_run_is_sent_to_the_collector_when_the_stream_ends() {
    let (collector_port, received) = collector();
    let app = serve_exporting(&format!("http://127.0.0.1:{collector_port}"));
    let (status, _, events) = serve_support::request(app.port, "GET", "/stalled", "", &[]).expect("the server answers");
    let events = events.as_str().unwrap();
    assert!(status == 200 && events.contains("event: chunk") && events.contains("request_timeout"), "{events}");
    let (_, body) = received.recv_timeout(Duration::from_secs(30)).expect("the collector receives the run");
    assert!(body.contains("/stalled"), "{body}");
    assert!(body.contains("this request did not finish within its 1-second limit"), "the run is sent with how it ended: {body}");
    let mut after = Vec::new();
    while let Ok((line, _)) = received.recv_timeout(Duration::from_millis(500)) {
        after.push(line);
    }
    assert!(!after.iter().any(|line| line.starts_with("POST /v1/traces")), "a run is sent once: {after:?}");
}

/// A program that exports to a collector whose variable is not set does
/// not start, and says which variable.
#[test]
fn an_unset_collector_variable_stops_the_server_by_name() {
    let stderr = refused_to_serve_exporting(None, "", None);
    assert!(stderr.contains("CORVID_TEST_OTLP_L4"), "{stderr}");
}

const COLLECTOR_AUTH: &str = r#", auth: header("x-honeycomb-team", secret("CORVID_TEST_COLLECTOR_KEY"))"#;

/// Collector credentials CC-2: `auth:` sends the secret's value in the
/// named header with each export, and the value never reaches the
/// server's own output.
#[test]
fn the_collector_credential_is_sent_in_its_header() {
    let (collector_port, received) = collector();
    let app = serve_exporting_with(&format!("http://127.0.0.1:{collector_port}"), COLLECTOR_AUTH, Some("key-1234"));
    let response = add_card(&app, r#"{"title":"Ship it"}"#);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let (head, _) = received.recv_timeout(Duration::from_secs(30)).expect("the collector receives the run");
    assert!(head.starts_with("POST /v1/traces"), "{head}");
    assert!(head.lines().any(|line| line == "x-honeycomb-team: key-1234"), "{head}");
}

/// A credential whose secret is not set stops the server before it
/// serves, naming the secret.
#[test]
fn a_missing_collector_secret_stops_the_server_by_name() {
    let stderr = refused_to_serve_exporting(Some("http://127.0.0.1:9"), COLLECTOR_AUTH, None);
    assert!(stderr.contains("CORVID_TEST_COLLECTOR_KEY"), "{stderr}");
}
