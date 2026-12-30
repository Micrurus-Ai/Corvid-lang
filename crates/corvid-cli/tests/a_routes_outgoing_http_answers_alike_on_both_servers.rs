//! A route's outgoing HTTP on `corvid serve` and on the server `corvid
//! build --target=server` makes, through the cases a real integration
//! meets first: a redirect within the host followed under `redirects:
//! same_host` and one to another host refused, a provider that fails twice
//! and answers on a declared `retry:`, a provider that never answers within
//! an operation's declared `timeout:`, and a typed body posted to a URL
//! known at run time. Each route gives the same status and body on both
//! servers, and the provider receives the same requests from each.
//!
//! The provider is the loopback HTTP proxy `outgoing_http` starts; both
//! servers send their requests for `api.example.com` to it through
//! `HTTP_PROXY`, so the egress policy sees the public name.

mod outgoing_http;
mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use outgoing_http::{lines, reply, Answer, Provider, Received};

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

effect http_write:
    cost: 1.0
    reversible: false
    trust: autonomous

type Message:
    text: String
    count: Int

type Receipt:
    id: Int

connector near:
    hosts: allowed_hosts
    timeout: 10s
    redirects: same_host
    retry: 2
    published: no
    modes: [real]
    operation fetch_near(url: String) -> Response<String> uses http_read:
        GET url
        response: text

connector slow:
    hosts: allowed_hosts
    timeout: 30s
    redirects: never
    published: no
    modes: [real]
    operation fetch_slow(url: String) -> Response<String> uses http_read:
        GET url
        response: text
        timeout: 1s

connector post:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation send(url: String, message: Message) -> Receipt uses http_write:
        POST url body message

traces: none

server pages:
    route GET "/moved" -> json String uses http_read:
        page = fetch_near("http://api.example.com/to-same")
        return page.status().to_string() + " " + page.body()

    route GET "/away" -> json String uses http_read:
        return fetch_near("http://api.example.com/to-other").body()

    route GET "/flaky" -> json String uses http_read:
        page = fetch_near("http://api.example.com/recovers")
        return page.status().to_string() + " " + page.body()

    route GET "/slow" -> json String uses http_read:
        return fetch_slow("http://api.example.com/silent").body()

    route POST "/send" body Message -> json Int uses http_write:
        return send("http://api.example.com/messages", body).id
"#;

const ALLOW: &str = "api.example.com,files.example.com";

struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The program on `corvid serve`, or built and started when `built`, with
/// the connector mode and allowed hosts each takes from its operator.
fn start(dir: &Path, proxy: &str, built: bool) -> Running {
    let mut command = if built {
        let mut command = serve_support::built_server(dir);
        command.env("CORVID_CONNECTOR_MODE", "real").env("CORVID_HTTP_ALLOW", ALLOW);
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
        .env("HTTP_PROXY", proxy)
        .env("http_proxy", proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .env_remove("HTTPS_PROXY")
        .env_remove("https_proxy")
        .env_remove("ALL_PROXY")
        .env_remove("all_proxy");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port)
}

/// A request's status and body.
fn ask(port: u16, method: &str, path: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("a status line");
    (status, body.to_string())
}

/// The provider: `/to-same` moves within its host, `/to-other` to another
/// allowed host, `/recovers` fails twice and answers the third time in
/// each server's three requests, `/silent` never answers, and `/messages`
/// takes a post.
fn answer(asked: &AtomicUsize, request: &Received) -> Answer {
    match request.line.split(' ').nth(1).unwrap_or_default() {
        "http://api.example.com/to-same" => reply("301 Moved Permanently", &[("location", "/moved")], ""),
        "http://api.example.com/to-other" => reply("302 Found", &[("location", "http://files.example.com/moved")], ""),
        "http://api.example.com/recovers" if asked.fetch_add(1, Ordering::SeqCst) % 3 != 2 => {
            reply("503 Service Unavailable", &[("content-type", "text/plain")], "busy")
        }
        "http://api.example.com/silent" => Answer::Silence,
        "http://api.example.com/messages" => reply("201 Created", &[("content-type", "application/json")], r#"{"id":7}"#),
        _ => reply("200 OK", &[("content-type", "text/plain")], "moved here"),
    }
}

#[test]
fn a_routes_outgoing_http_answers_alike_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "[http]\nallow = [\"api.example.com\", \"files.example.com\"]\n").unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let provider = Provider::start(move |request| answer(&counted, request));
    let requests: [(&str, &str, &str); 5] = [
        ("GET", "/moved", ""),
        ("GET", "/away", ""),
        ("GET", "/flaky", ""),
        ("GET", "/slow", ""),
        ("POST", "/send", r#"{"text": "hello, world", "count": 3}"#),
    ];

    let mut seen = Vec::new();
    for built in [false, true] {
        let server = start(dir.path(), &provider.proxy, built);
        provider.take();
        let mut answered = Vec::new();
        let mut sent = Vec::new();
        for (method, path, body) in requests {
            answered.push(ask(server.1, method, path, body));
            let received = provider.take();
            sent.push((lines(&received), received.iter().map(|r| String::from_utf8_lossy(&r.body).into_owned()).collect::<Vec<_>>()));
        }
        seen.push((answered, sent));
    }
    let (built, served) = (seen.pop().unwrap(), seen.pop().unwrap());

    for (index, (method, path, _)) in requests.iter().enumerate() {
        let context = format!("{method} {path}: corvid serve, then the built server");
        assert_eq!(built.0[index], served.0[index], "{context}: the status and body");
        assert_eq!(built.1[index], served.1[index], "{context}: what the provider received");
    }

    // What both did, checked once.
    let on = |path: &str| format!("GET http://api.example.com{path} HTTP/1.1");
    assert_eq!(served.0[0], (200, r#""200 moved here""#.to_string()), "a redirect within the host is followed");
    assert_eq!(served.1[0].0, [on("/to-same"), on("/moved")]);
    assert_eq!(served.0[1].0, 500, "a redirect to another host is refused: {}", served.0[1].1);
    assert_eq!(served.1[1].0, [on("/to-other")], "the other host is not reached");
    assert_eq!(served.0[2], (200, r#""200 moved here""#.to_string()), "the third try answers");
    assert_eq!(served.1[2].0, [on("/recovers"), on("/recovers"), on("/recovers")], "the request and its two retries");
    assert_eq!(served.0[3].0, 500, "a provider that never answers is given up on: {}", served.0[3].1);
    assert_eq!(served.0[4], (200, "7".to_string()), "the posted message's receipt");
    assert_eq!(served.1[4].0, ["POST http://api.example.com/messages HTTP/1.1"]);
    let posted: serde_json::Value = serde_json::from_str(&served.1[4].1[0]).expect("the body is JSON");
    assert_eq!(posted, serde_json::json!({ "text": "hello, world", "count": 3 }));
}
