//! A route that calls a connector, on `corvid serve` and on the server
//! `corvid build --target=server` makes. Both reach the provider the same
//! way and give the same answer: a page fetched from an allowed host, a
//! host outside the allow list refused, and a private address refused even
//! when the allow list names it, as a typed error the route answers with.
//! Both record the fetch in the request's run the same way, event for event.
//!
//! The provider is a loopback HTTP proxy. Both servers send the request for
//! the public name `api.example.com` to it through `HTTP_PROXY`, so the
//! egress policy sees the public name, as it would in production; nothing
//! lets a loopback address through for testing.

mod serve_support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

type FetchError:
    | Unreachable(reason: String)

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text
    operation try_fetch(url: String) -> Result<Response<String>, FetchError> uses http_read:
        GET url
        response: text
        on failure -> Unreachable

agent described(r: Result<Response<String>, FetchError>) -> String:
    return match r:
        Ok(answer) -> "ok " + answer.body()
        Err(Unreachable(reason)) -> "unreachable: " + reason

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server pages:
    route GET "/page" -> json String uses http_read:
        page = fetch("http://api.example.com/status")
        return page.status().to_string() + " " + page.body()

    route GET "/elsewhere" -> json String uses http_read:
        return fetch("http://other.example.org/status").body()

    route GET "/private" -> json String uses http_read:
        return described(try_fetch("http://127.0.0.1:9/status"))
"#;

/// A loopback HTTP proxy standing in for every provider: it answers each
/// request with a small page and keeps the request line it received.
fn provider() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let received = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&received);
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            let mut reader = BufReader::new(socket);
            let mut first = String::new();
            if reader.read_line(&mut first).is_err() {
                continue;
            }
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line == "\r\n" => break,
                    Ok(_) => {}
                }
            }
            kept.lock().unwrap().push(first.trim_end().to_string());
            let reply = "<p>ok</p>";
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (address, received)
}

struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The program on `corvid serve`, or built and started when `built`, with
/// the settings an operator gives each: the connector mode and the hosts it
/// may reach, in `corvid.toml` for `corvid serve` and in the environment
/// for the built server, which carries no project file.
fn start(dir: &Path, traces: &Path, proxy: &str, built: bool) -> Running {
    let mut command = if built {
        let mut command = serve_support::built_server(dir);
        command.env("CORVID_CONNECTOR_MODE", "real").env("CORVID_HTTP_ALLOW", "api.example.com,127.0.0.1");
        command
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command
            .args(["serve", "main.cor", "--listen", "127.0.0.1:0", "--mode", "real"])
            .current_dir(dir)
            .env_remove("CORVID_HTTP_ALLOW")
            .env_remove("CORVID_CONNECTOR_MODE");
        command
    };
    command
        .stderr(Stdio::null())
        .env("CORVID_TEST_TRACE_DIR", traces)
        .env("HTTP_PROXY", proxy)
        .env("http_proxy", proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port)
}

/// A GET's status, body and the run that served it.
fn get(port: u16, path: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("a status line");
    let run = head
        .lines()
        .find_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("corvid-run")).map(|(_, value)| value.trim().to_string()))
        .unwrap_or_else(|| panic!("{path}: no Corvid-Run header: {head}"));
    (status, body.to_string(), run)
}

/// The run's events, without what differs between any two runs: times,
/// the run id, the date the provider's answer carries, and the trace's
/// header, which names the engine that wrote it.
fn run_events(traces: &Path, run: &str) -> Vec<serde_json::Value> {
    let path = traces.join(format!("{run}.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|event| !matches!(event["kind"].as_str(), Some("schema_header" | "seed_read")))
        .map(|mut event| {
            let fields = event.as_object_mut().unwrap();
            for key in ["ts_ms", "run_id", "elapsed_ms", "response_headers"] {
                fields.remove(key);
            }
            drop_volatile(&mut event);
            event
        })
        .collect()
}

/// Drops, at any depth, what differs between two runs of one request: the
/// run's id and times, and the provider's `date` header.
fn drop_volatile(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            if let Some(serde_json::Value::Array(headers)) = fields.get_mut("headers") {
                headers.retain(|pair| pair.get(0).and_then(|name| name.as_str()) != Some("date"));
            }
            for key in ["run_id", "run", "ts_ms", "elapsed_ms", "started_ms", "duration_ms"] {
                fields.remove(key);
            }
            fields.values_mut().for_each(drop_volatile);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(drop_volatile),
        _ => {}
    }
}

#[test]
fn a_route_that_calls_a_connector_answers_alike_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "[http]\nallow = [\"api.example.com\", \"127.0.0.1\"]\n").unwrap();
    let (proxy, received) = provider();

    let mut seen = Vec::new();
    for built in [false, true] {
        let traces = tempfile::tempdir().unwrap();
        let server = start(dir.path(), traces.path(), &proxy, built);
        received.lock().unwrap().clear();
        let (page_status, page_body, page_run) = get(server.1, "/page");
        let (elsewhere_status, elsewhere_body, _) = get(server.1, "/elsewhere");
        let (private_status, private_body, _) = get(server.1, "/private");
        let sent = std::mem::take(&mut *received.lock().unwrap());
        // The runner ends its run before the server answers, so the trace
        // is complete by now.
        drop(server);
        let events = run_events(traces.path(), &page_run);
        seen.push((
            [(page_status, page_body), (elsewhere_status, elsewhere_body), (private_status, private_body)],
            sent,
            events,
        ));
    }
    let (built, served) = (seen.pop().unwrap(), seen.pop().unwrap());

    assert_eq!(built.0, served.0, "each route's status and body: corvid serve, then the built server");
    assert_eq!(built.1, served.1, "what each server sent the provider");
    assert_eq!(built.2, served.2, "the record of the fetch: corvid serve, then the built server");

    // What both said, checked once.
    let [(page_status, page_body), (elsewhere_status, elsewhere_body), (private_status, private_body)] = &served.0;
    assert_eq!((*page_status, page_body.as_str()), (200, r#""200 <p>ok</p>""#));
    assert_eq!(*elsewhere_status, 500, "{elsewhere_body}");
    assert_eq!(*private_status, 200, "{private_body}");
    assert!(private_body.contains("unreachable: ") && private_body.contains("structural SSRF block"), "{private_body}");
    assert_eq!(served.1, ["GET http://api.example.com/status HTTP/1.1"], "only the allowed host was reached");
    let kinds: Vec<&str> = served.2.iter().filter_map(|event| event["kind"].as_str()).collect();
    assert!(kinds.contains(&"http_exchange"), "the fetch is recorded: {kinds:?}");
}
