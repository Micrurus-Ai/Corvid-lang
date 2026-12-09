//! A built server runs the program's routes as `corvid serve` does (native
//! route handlers NR-1, `docs/proposals/native-route-handlers.md`).
//!
//! One program is served by `corvid serve` on the interpreter and by the
//! server `corvid build --target=server` produces, and every request gets
//! the same status and the same body from both: typed path and query
//! parameters, JSON and HTML answers, a bad parameter's 400, 404 and 405.
//! A route native code cannot run yet is refused at build, by name.

mod serve_support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SHOP: &str = r#"
type OrderView:
    id: Int
    status: String
    tags: List<String>

type OrderQuery:
    status: Option<String>
    tag: List<String>

traces: none

server shop:
    route GET "/orders/{id: Int}" query OrderQuery -> json OrderView:
        status = match query.status:
            Some(s) -> s
            None -> "open"
        return OrderView(path.id, status, query.tag)

    route GET "/" -> html:
        return "<h1>Shop</h1>"
"#;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A request's status, content type and body.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

fn request(addr: &str, method: &str, path: &str) -> Answer {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).expect("read timeout");
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").expect("write request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read answer");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("status line");
    let content_type = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-type").then(|| value.trim().to_ascii_lowercase())
        })
        .unwrap_or_default();
    Answer { status, content_type, body: body.to_string() }
}

/// JSON bodies compare as values, so key order does not matter.
fn same_body(served: &Answer, built: &Answer) -> bool {
    match (serde_json::from_str::<serde_json::Value>(&served.body), serde_json::from_str::<serde_json::Value>(&built.body)) {
        (Ok(a), Ok(b)) => a == b,
        _ => served.body == built.body,
    }
}

fn write_program(dir: &Path, source: &str) -> PathBuf {
    let src_dir = dir.join("src");
    std::fs::create_dir_all(&src_dir).expect("src dir");
    let path = src_dir.join("shop.cor");
    std::fs::write(&path, source).expect("write source");
    path
}

fn build_server(dir: &Path, source: &Path) -> std::process::Output {
    Command::new(corvid_bin())
        .arg("build")
        .arg(source)
        .arg("--target=server")
        .current_dir(dir)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build")
}

fn start_built(dir: &Path) -> (ChildGuard, String) {
    let binary = dir.join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" });
    let child = Command::new(&binary)
        .env("CORVID_PORT", "0")
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start the built server");
    let mut child = ChildGuard(child);
    let mut reader = BufReader::new(child.0.stdout.take().expect("server stdout"));
    let mut line = String::new();
    let start = Instant::now();
    while line.is_empty() && start.elapsed() < Duration::from_secs(20) {
        reader.read_line(&mut line).expect("read listening line");
    }
    let addr = line.trim().strip_prefix("listening: http://").unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}")).to_string();
    (child, addr)
}

#[test]
fn the_built_server_answers_every_request_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), SHOP);
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\nstdout={}\nstderr={}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    let (_built_server, built_addr) = start_built(dir.path());

    let (served, port) = serve_support::serve_on_its_own_port(Command::new(corvid_bin()).arg("serve").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path()));
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");

    let cases = [
        ("GET", "/orders/7?status=late&tag=a&tag=b", 200),
        ("GET", "/orders/7", 200),
        ("GET", "/orders/7?tag=caf%C3%A9+au+lait", 200),
        ("GET", "/orders/seven", 400),
        ("GET", "/orders/7?status=late&status=early", 400),
        ("GET", "/", 200),
        ("GET", "/missing", 404),
        ("POST", "/orders/7", 405),
        ("POST", "/missing", 404),
    ];
    for (method, path, status) in cases {
        let served = request(&served_addr, method, path);
        let built = request(&built_addr, method, path);
        assert_eq!(served.status, status, "`corvid serve` on {method} {path}: {served:?}");
        assert_eq!(built.status, served.status, "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        assert_eq!(
            built.content_type.split(';').next(),
            served.content_type.split(';').next(),
            "{method} {path}: corvid serve gave {served:?}, the built server {built:?}"
        );
    }

    let order = request(&built_addr, "GET", "/orders/7?status=late&tag=a&tag=b");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&order.body).unwrap(), serde_json::json!({ "id": 7, "status": "late", "tags": ["a", "b"] }));
    let page = request(&built_addr, "GET", "/");
    assert_eq!(page.body, "<h1>Shop</h1>");
    assert!(page.content_type.starts_with("text/html"), "{page:?}");
}

#[test]
fn a_route_native_code_cannot_run_yet_is_refused_at_build_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(
        dir.path(),
        r#"
type Note:
    text: String

traces: none

server notes:
    route GET "/notes" -> json String:
        return "ok"

    route POST "/notes" body Note -> json String:
        return body.text
"#,
    );
    let out = build_server(dir.path(), &source);
    assert!(!out.status.success(), "the build should refuse a POST route");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let said = format!("{stdout}{stderr}");
    assert!(said.contains("cannot be built as a server yet"), "{said}");
    assert!(said.contains("route `POST /notes`"), "{said}");
    assert!(said.contains("corvid serve"), "{said}");
    assert!(!said.contains("route `GET /notes`"), "only the refused route is named: {said}");
}
