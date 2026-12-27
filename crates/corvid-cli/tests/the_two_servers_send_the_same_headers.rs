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

@approval(role: "reviewer", risk: "stock_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action restock(amount: Int) -> Int requires authenticated:
    approve Restock(amount)
    return amount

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

fn serve(dir: &Path) -> (Guard, u16) {
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    start(serve, dir)
}

/// One request both servers are sent: what it is called, its method, its
/// path, its body and its headers.
type Asked = (&'static str, &'static str, &'static str, &'static str, Vec<(String, String)>);

/// One answer: what its request is called, its status and its headers.
type Answered = (&'static str, u16, Vec<(String, String)>);

/// The status and the headers of an answer, each header's name in lower
/// case. The body is not read as text: a compressed one is not.
fn headers_of(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> (u16, Vec<(String, String)>) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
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

fn asked(state: &Path) -> Vec<Asked> {
    let reviewer = serve_support::seed_actor(state, "rhea", "reviewer");
    let gzip = |headers: &[(String, String)]| serve_support::with(headers, ("Accept-Encoding", "gzip"));
    let page = |headers: &[(String, String)]| serve_support::with(headers, ("Accept", "text/html"));
    let json = |headers: &[(String, String)]| serve_support::with(headers, ("Content-Type", "application/json"));
    // A form a person's browser posts from a page.
    let form = |headers: &[(String, String)]| serve_support::with(&page(headers), ("Content-Type", "application/x-www-form-urlencoded"));
    let script = corvid_runtime::page_forms::FORMS_SCRIPT_PATH;
    vec![
        ("a public page", "GET", "/", "", page(&[])),
        ("a public page, compressed", "GET", "/", "", gzip(&page(&[]))),
        ("a public JSON answer", "GET", "/stock", "", vec![]),
        ("the contract, compressed", "GET", "/.well-known/corvid", "", gzip(&[])),
        ("a signed-in page", "GET", "/", "", page(&reviewer)),
        ("a signed-in page, asked compressed", "GET", "/", "", gzip(&page(&reviewer))),
        ("approvals asked with no sign-in", "GET", "/__approvals", "", vec![]),
        ("a reviewer's approvals", "GET", "/__approvals", "", reviewer.clone()),
        ("a reviewer's approvals page", "GET", "/__approvals", "", page(&reviewer)),
        ("a held action, from JSON", "POST", "/actions/restock", r#"{"amount": 3}"#, json(&reviewer)),
        ("a held action, from a page", "POST", "/actions/restock", "amount=4", form(&reviewer)),
        ("an asset", "GET", "/assets/notice.txt", "", vec![]),
        ("an asset fetched signed in", "GET", "/assets/notice.txt", "", reviewer.clone()),
        ("an asset fetched signed in, compressed", "GET", "/assets/notice.txt", "", gzip(&reviewer)),
        ("the page script fetched signed in", "GET", script, "", reviewer.clone()),
        ("the page script fetched signed in, compressed", "GET", script, "", gzip(&reviewer)),
        ("a POST to an asset", "POST", "/assets/notice.txt", "", vec![]),
    ]
}

fn answers(port: u16, state: &Path) -> Vec<Answered> {
    asked(state)
        .into_iter()
        .map(|(what, method, path, body, headers)| {
            let (status, headers) = headers_of(port, method, path, body, &headers);
            (what, status, serve_support::compared_headers(&headers))
        })
        .collect()
}

/// The value of the header `name` on the answer called `what`.
fn header(answers: &[Answered], what: &str, name: &str) -> Option<String> {
    let (_, _, headers) = answers.iter().find(|(said, ..)| *said == what).unwrap_or_else(|| panic!("{what}"));
    headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone())
}

fn status(answers: &[Answered], what: &str) -> u16 {
    answers.iter().find(|(said, ..)| *said == what).map(|(_, status, _)| *status).unwrap_or_else(|| panic!("{what}"))
}

/// What both servers are held to, asked of one server's answers.
fn follows_the_shared_rule(answers: &[Answered]) {
    let header = |what: &str, name: &str| header(answers, what, name);
    // Rule 1: one person's answer is kept by no cache; a fixed file keeps
    // its own policy, whoever asks.
    assert_eq!(header("a signed-in page", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
    assert_eq!(header("a reviewer's approvals", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
    assert_eq!(header("a reviewer's approvals page", "cache-control").as_deref(), Some("private, no-store"), "{answers:#?}");
    assert_eq!(header("a public page", "cache-control"), None, "{answers:#?}");
    assert_eq!(header("an asset fetched signed in", "cache-control"), header("an asset", "cache-control"), "{answers:#?}");
    assert_eq!(header("the page script fetched signed in", "cache-control").as_deref(), Some("no-cache"), "{answers:#?}");
    // Rule 2: an action held for approval says where to read it, from a
    // page as from JSON.
    for held in ["a held action, from JSON", "a held action, from a page"] {
        assert_eq!(status(answers, held), 202, "{held}: {answers:#?}");
        assert_eq!(header(held, "location").as_deref(), Some("/__approvals/<id>"), "{held}: {answers:#?}");
    }
    assert!(header("a held action, from a page", "content-type").is_some_and(|kind| kind.starts_with("text/html")), "{answers:#?}");
    // Rule 3: an answer names its request.
    assert_eq!(header("a public JSON answer", "x-corvid-request-id").as_deref(), Some("(an id)"), "{answers:#?}");
    assert_eq!(header("a signed-in page", "x-corvid-request-id").as_deref(), Some("(an id)"), "{answers:#?}");
    // Rule 4: an answer that is the same for everyone is compressed when
    // asked; one person's never is.
    for compressed in ["a public page, compressed", "the contract, compressed", "an asset fetched signed in, compressed", "the page script fetched signed in, compressed"] {
        assert_eq!(header(compressed, "content-encoding").as_deref(), Some("gzip"), "{compressed}: {answers:#?}");
        assert_eq!(header(compressed, "vary").as_deref(), Some("accept-encoding"), "{compressed}: {answers:#?}");
    }
    assert_eq!(header("a signed-in page, asked compressed", "content-encoding"), None, "a private answer is never compressed: {answers:#?}");
    assert_eq!(header("a public page", "content-encoding"), None, "nothing is compressed unless asked: {answers:#?}");
    // Rule 6: a method an asset does not take is refused with the failure
    // body.
    assert_eq!(status(answers, "a POST to an asset"), 405, "{answers:#?}");
    assert_eq!(header("a POST to an asset", "content-type").as_deref(), Some("application/json"), "{answers:#?}");
    assert!(header("a POST to an asset", "allow").is_some_and(|allow| allow.contains("GET")), "{answers:#?}");
}

/// The answers a built server does not name the request on yet: its fixed
/// files and its contract are answered outside the path that makes a
/// request's id. `corvid serve` names every answer, as the proposal's rule
/// 3 says, so on these the id is left out of the comparison. This list is
/// emptied when a built server names them too.
const A_BUILT_SERVER_DOES_NOT_NAME_YET: [&str; 6] = [
    "the contract, compressed",
    "an asset",
    "an asset fetched signed in",
    "an asset fetched signed in, compressed",
    "the page script fetched signed in",
    "the page script fetched signed in, compressed",
];

/// `headers` as they are compared for the answer called `what`.
fn as_compared(what: &str, headers: &[(String, String)]) -> Vec<(String, String)> {
    let unnamed = A_BUILT_SERVER_DOES_NOT_NAME_YET.contains(&what);
    headers.iter().filter(|(name, _)| !(unnamed && name == "x-corvid-request-id")).cloned().collect()
}

#[test]
fn the_two_servers_send_the_same_headers() {
    let served_project = project();
    let built_project = project();
    let (_served, served_port) = serve(served_project.path());
    let (_built, built_port) = start(serve_support::built_server_of(built_project.path(), "src/main.cor"), built_project.path());
    let from_serve = answers(served_port, &served_project.path().join("state"));
    let from_built = answers(built_port, &built_project.path().join("state"));

    // Every request is compared before any is reported, so one run names
    // every answer the two servers differ on.
    let differing: Vec<String> = from_serve
        .iter()
        .zip(&from_built)
        .filter(|((what, served_status, served), (_, built_status, built))| (served_status, as_compared(what, served)) != (built_status, as_compared(what, built)))
        .map(|((what, served_status, served), (_, built_status, built))| format!("{what}:\n  corvid serve answered {served_status} {served:?}\n  the built server answered {built_status} {built:?}"))
        .collect();
    assert!(differing.is_empty(), "corvid serve and the built server differ on {} of {} answers:\n{}", differing.len(), from_serve.len(), differing.join("\n"));
    for answers in [&from_built, &from_serve] {
        follows_the_shared_rule(answers);
    }
    // Rule 5: a connection stays open.
    assert!(keeps_the_connection(built_port) && keeps_the_connection(served_port), "both servers keep a connection open");
}

/// `corvid serve`'s half on its own, which needs no server to be built:
/// the same rules, asked of `corvid serve` alone.
#[test]
fn corvid_serve_decides_its_headers_by_the_shared_rule() {
    let served_project = project();
    let (_served, port) = serve(served_project.path());
    let answers = answers(port, &served_project.path().join("state"));
    follows_the_shared_rule(&answers);
    // Every answer names its request: a fixed file and a refusal too.
    for (what, _, headers) in &answers {
        assert!(headers.iter().any(|(name, value)| name == "x-corvid-request-id" && value == "(an id)"), "{what}: {headers:?}");
    }
    assert!(keeps_the_connection(port), "the connection stays open after an answer");
}

/// The built server's half on its own: the same rules, asked of the built
/// server alone.
#[test]
fn a_built_server_decides_its_headers_by_the_shared_rule() {
    let built_project = project();
    let (_built, port) = start(serve_support::built_server_of(built_project.path(), "src/main.cor"), built_project.path());
    let answers = answers(port, &built_project.path().join("state"));
    follows_the_shared_rule(&answers);
    assert!(keeps_the_connection(port), "the connection stays open after an answer");
}
