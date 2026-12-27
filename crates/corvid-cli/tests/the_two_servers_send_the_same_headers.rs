//! The two servers send the same headers for the same answer
//! (docs/proposals/the-two-servers-send-the-same-headers.md). Each server
//! decides an answer's cache rule and its compression by
//! `corvid_runtime::answer_headers`: an answer the program made for a
//! signed-in caller is `private, no-store` and never compressed; a fixed
//! file keeps its own policy and is compressed whoever asks; every answer
//! names its request; a `405` carries the failure body.

mod serve_support;

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command};

const SHOP: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

traces: none

server shop:
    route GET "/" -> html requires anyone:
        return match actor:
            Some(person) -> "Signed in as " + person.id + ". The shop is open from nine to five, every day but Sunday."
            None -> "Sign in to see your orders. The shop is open from nine to five, every day but Sunday."

    route GET "/stock" -> json Int:
        return 12
"#;

const NOTICE: &str = "Open from nine to five, every day but Sunday, and on holidays by appointment.\n";

const SETTINGS: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
];

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("assets")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.cor"), SHOP).unwrap();
    std::fs::write(dir.path().join("assets/notice.txt"), NOTICE).unwrap();
    dir
}

fn start(mut command: Command, dir: &Path) -> (Guard, u16) {
    command.env_remove("CORVID_SERVE_DATA_DIR").envs(SETTINGS).env("CORVID_SERVE_DATA_DIR", dir.join("state"));
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

/// The status and the headers of an answer, each header's name in lower
/// case. The body is not read as text: a compressed one is not.
fn headers_of(port: u16, method: &str, path: &str, headers: &[(String, String)]) -> (u16, Vec<(String, String)>) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let end = raw.windows(4).position(|window| window == b"\r\n\r\n").expect("an answer's head");
    let head = String::from_utf8_lossy(&raw[..end]).to_string();
    let mut lines = head.split("\r\n");
    let status = lines.next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse().ok()).expect("a status");
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    (status, headers)
}

/// Whether one connection carries two requests: the server keeps it open
/// after its first answer when the client does not ask it to close.
fn keeps_the_connection(port: u16) -> bool {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    let ask = b"GET /stock HTTP/1.1\r\nHost: localhost\r\n\r\n";
    stream.write_all(ask).unwrap();
    // The first answer, read to the end of its body by its length.
    let mut raw = Vec::new();
    let mut byte = [0u8; 1];
    while !raw.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            return false;
        }
        raw.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&raw).to_ascii_lowercase();
    let length: usize = head.lines().find_map(|line| line.strip_prefix("content-length:")).and_then(|value| value.trim().parse().ok()).expect("a length");
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).unwrap();
    if stream.write_all(ask).is_err() {
        return false;
    }
    let mut second = [0u8; 12];
    stream.read_exact(&mut second).is_ok() && second.starts_with(b"HTTP/1.1 200")
}

/// An answer's headers as the two servers are held to them: `date` left
/// out, a request's id kept as whether it is there, and a cookie as its
/// name, since each server makes its own.
fn compared(headers: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut kept: Vec<(String, String)> = headers
        .into_iter()
        // `date` differs by the moment; `connection: close` echoes the test's
        // own request.
        .filter(|(name, _)| name != "date" && name != "connection")
        .map(|(name, value)| match name.as_str() {
            "x-corvid-request-id" => (name, if value.is_empty() { "(empty)" } else { "(an id)" }.to_string()),
            "set-cookie" => (name, value.split('=').next().unwrap_or("").to_string()),
            _ => (name, value),
        })
        .collect();
    kept.sort();
    kept
}

fn asked(state: &Path) -> Vec<(&'static str, &'static str, &'static str, Vec<(String, String)>)> {
    let reviewer = serve_support::seed_actor(state, "rhea", "reviewer");
    let gzip = |headers: &[(String, String)]| serve_support::with(headers, ("Accept-Encoding", "gzip"));
    let page = |headers: &[(String, String)]| serve_support::with(headers, ("Accept", "text/html"));
    vec![
        ("a public page", "GET", "/", page(&[])),
        ("a public page, compressed", "GET", "/", gzip(&page(&[]))),
        ("a public JSON answer", "GET", "/stock", vec![]),
        ("a signed-in page", "GET", "/", page(&reviewer)),
        ("a signed-in page, asked compressed", "GET", "/", gzip(&page(&reviewer))),
        ("a reviewer's approvals", "GET", "/__approvals", reviewer.clone()),
        ("a reviewer's approvals page", "GET", "/__approvals", page(&reviewer)),
        ("an asset", "GET", "/assets/notice.txt", vec![]),
        ("an asset fetched signed in", "GET", "/assets/notice.txt", reviewer.clone()),
        ("an asset fetched signed in, compressed", "GET", "/assets/notice.txt", gzip(&reviewer)),
        ("a POST to an asset", "POST", "/assets/notice.txt", vec![]),
        ("the API document", "GET", "/openapi.json", vec![]),
        ("the page stream script, signed in and compressed", "GET", corvid_runtime::page_stream::SCRIPT_PATH, gzip(&reviewer)),
    ]
}

fn answers(port: u16, state: &Path) -> Vec<(&'static str, u16, Vec<(String, String)>)> {
    asked(state)
        .into_iter()
        .map(|(what, method, path, headers)| {
            let (status, headers) = headers_of(port, method, path, &headers);
            (what, status, compared(headers))
        })
        .collect()
}

#[test]
#[ignore = "corvid serve's half is not built: it does not yet decide its headers by answer_headers"]
fn the_two_servers_send_the_same_headers() {
    let served_project = project();
    let built_project = project();
    let (_served, served_port) = {
        let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
        serve.args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]).current_dir(served_project.path());
        start(serve, served_project.path())
    };
    let (_built, built_port) = start(serve_support::built_server_of(built_project.path(), "src/main.cor"), built_project.path());
    let from_serve = answers(served_port, &served_project.path().join("state"));
    let from_built = answers(built_port, &built_project.path().join("state"));

    let header = |answers: &[(&str, u16, Vec<(String, String)>)], what: &str, name: &str| {
        let (_, _, headers) = answers.iter().find(|(said, ..)| *said == what).unwrap_or_else(|| panic!("{what}"));
        headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone())
    };
    for answers in [&from_built, &from_serve] {
        assert_eq!(header(answers, "a signed-in page", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
        assert_eq!(header(answers, "a signed-in page, asked compressed", "content-encoding"), None, "{answers:#?}");
        assert_eq!(header(answers, "a public page, compressed", "content-encoding").as_deref(), Some("gzip"), "{answers:#?}");
        assert_eq!(header(answers, "an asset fetched signed in, compressed", "content-encoding").as_deref(), Some("gzip"), "{answers:#?}");
        assert_ne!(header(answers, "an asset fetched signed in", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
        assert_eq!(header(answers, "a public JSON answer", "x-corvid-request-id").as_deref(), Some("(an id)"), "{answers:#?}");
        assert_eq!(header(answers, "a POST to an asset", "content-type").as_deref(), Some("application/json"), "{answers:#?}");
    }
    assert!(keeps_the_connection(built_port) && keeps_the_connection(served_port), "both servers keep a connection open");
    for ((what, served_status, served), (_, built_status, built)) in from_serve.iter().zip(&from_built) {
        assert_eq!((served_status, served), (built_status, built), "{what}: corvid serve and the built server differ");
    }
}

/// The built server's half, held on its own until `corvid serve`'s is
/// built: the same rules, asked of the built server alone.
#[test]
fn a_built_server_decides_its_headers_by_the_shared_rule() {
    let built_project = project();
    let (_built, port) = start(serve_support::built_server_of(built_project.path(), "src/main.cor"), built_project.path());
    let answers = answers(port, &built_project.path().join("state"));
    let header = |what: &str, name: &str| {
        let (_, _, headers) = answers.iter().find(|(said, ..)| *said == what).unwrap_or_else(|| panic!("{what}"));
        headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone())
    };
    let status = |what: &str| answers.iter().find(|(said, ..)| *said == what).map(|(_, status, _)| *status);
    assert_eq!(header("a signed-in page", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
    assert_eq!(header("a signed-in page, asked compressed", "content-encoding"), None, "a private answer is never compressed: {answers:#?}");
    assert_eq!(header("a public page", "cache-control"), None, "{answers:#?}");
    assert_eq!(header("a public page, compressed", "content-encoding").as_deref(), Some("gzip"), "{answers:#?}");
    assert_eq!(header("an asset fetched signed in, compressed", "content-encoding").as_deref(), Some("gzip"), "{answers:#?}");
    assert_eq!(header("an asset fetched signed in", "cache-control"), header("an asset", "cache-control"), "{answers:#?}");
    assert_eq!(header("a reviewer's approvals", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
    assert!(keeps_the_connection(port), "the connection stays open after an answer");
    for what in ["an asset", "the API document", "a public JSON answer", "a signed-in page"] {
        assert_eq!(header(what, "x-corvid-request-id").as_deref(), Some("(an id)"), "{what} names its request: {answers:#?}");
    }
    assert_eq!(header("the page stream script, signed in and compressed", "content-encoding").as_deref(), Some("gzip"), "the page script is the same for everyone: {answers:#?}");
    assert_eq!(status("a POST to an asset"), Some(405), "{answers:#?}");
    assert_eq!(header("a POST to an asset", "content-type").as_deref(), Some("application/json"), "{answers:#?}");
    assert!(header("a POST to an asset", "allow").is_some_and(|allow| allow.contains("GET")), "{answers:#?}");
}
