//! A built server runs the program's routes as `corvid serve` does
//! (`docs/proposals/native-route-handlers.md`).
//!
//! One program is served by `corvid serve` on the interpreter and by the
//! server `corvid build --target=server` produces, and every request gets
//! the same status and the same body from both: typed path and query
//! parameters, JSON and form bodies, JSON and HTML answers, a bad
//! parameter's or body's 400, 404, 405 and 415.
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
    tag: List<String> where len_between(0, 2)

type NewOrder:
    item: String
    quantity: Int where between(1, 10)
    tags: List<String>

type OrderForm:
    item: String
    quantity: Int where between(1, 10)

type Created:
    item: String
    quantity: Int
    tags: List<String>

traces: none

server shop:
    route GET "/orders/{id: Int}" query OrderQuery -> json OrderView:
        status = match query.status:
            Some(s) -> s
            None -> "open"
        return OrderView(path.id, status, query.tag)

    route GET "/" -> html:
        return "<h1>Shop</h1>"

    route GET "/orders" -> json String:
        return "every order"

    route POST "/orders" body NewOrder -> json Created:
        return Created(body.item, body.quantity, body.tags)

    route PUT "/orders/{id: Int}/form" form OrderForm -> json Created:
        return Created(body.item + " #" + path.id.to_string(), body.quantity, ["form"])

    route DELETE "/orders/{id: Int}" -> json Int:
        return path.id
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

/// A request's status, content type, run and body.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    content_type: String,
    /// The `Corvid-Run` header: the run that served the request.
    run: Option<String>,
    /// The `Cache-Control` header, when the answer carries one.
    cache_control: Option<String>,
    /// The `Location` header, when the answer sends its caller elsewhere.
    location: Option<String>,
    body: String,
}

fn request(addr: &str, method: &str, path: &str) -> Answer {
    send(addr, method, path, None, "")
}

/// A request with `body`, sent as `content_type` when one is given.
fn send(addr: &str, method: &str, path: &str, content_type: Option<&str>, body: &str) -> Answer {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).expect("read timeout");
    let content_type = content_type.map(|ty| format!("Content-Type: {ty}\r\n")).unwrap_or_default();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{content_type}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).expect("write request");
    // A server may answer before reading a body it refuses.
    let _ = stream.write_all(body.as_bytes());
    // A server that refuses a body before reading it may close the
    // connection while the body is still arriving; its answer came first.
    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(error) if !raw.is_empty() => {
                eprintln!("connection closed after the answer: {error}");
                break;
            }
            Err(error) => panic!("read answer: {error}"),
        }
    }
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("status line");
    let header = |wanted: &str| {
        head.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case(wanted).then(|| value.trim().to_string())
        })
    };
    let content_type = header("content-type").unwrap_or_default().to_ascii_lowercase();
    Answer { status, content_type, run: header("corvid-run"), cache_control: header("cache-control"), location: header("location"), body: body.to_string() }
}

/// The same bytes: a client may read a body as text, so key order counts.
fn same_body(served: &Answer, built: &Answer) -> bool {
    served.body == built.body
}

fn write_program(dir: &Path, source: &str) -> PathBuf {
    let src_dir = dir.join("src");
    std::fs::create_dir_all(&src_dir).expect("src dir");
    let path = src_dir.join("shop.cor");
    std::fs::write(&path, source).expect("write source");
    path
}

fn build_server(dir: &Path, source: &Path) -> std::process::Output {
    build_server_with(dir, source, &[])
}

/// The built server for a test that sets a test switch, such as the mock
/// model: only a server built for tests reads one, as only
/// `corvid serve --for-tests` does.
fn build_server_for_tests(dir: &Path, source: &Path) -> std::process::Output {
    build_server_with(dir, source, &["--for-tests"])
}

fn build_server_with(dir: &Path, source: &Path, flags: &[&str]) -> std::process::Output {
    Command::new(corvid_bin())
        .arg("build")
        .arg(source)
        .arg("--target=server")
        .args(flags)
        .current_dir(dir)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build")
}

fn start_built(dir: &Path) -> (ChildGuard, String) {
    start_built_with::<&str>(dir, &[])
}

/// Start the built server with `env` set, as an operator would.
fn start_built_with<V: AsRef<std::ffi::OsStr>>(dir: &Path, env: &[(&str, V)]) -> (ChildGuard, String) {
    let binary = dir.join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" });
    let mut command = Command::new(&binary);
    command.envs(env.iter().map(|(name, value)| (*name, value.as_ref())))
        .env("CORVID_PORT", "0")
        .current_dir(dir)
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (ChildGuard(child), format!("127.0.0.1:{port}"))
}

#[test]
fn the_built_server_answers_every_request_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), SHOP);
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\nstdout={}\nstderr={}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    let (_built_server, built_addr) = start_built(dir.path());

    let (served, port) = serve_support::serve_on_its_own_port(Command::new(corvid_bin()).arg("serve").arg("--for-tests").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path()));
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");

    let cases = [
        ("GET", "/orders/7?status=late&tag=a&tag=b", 200),
        ("GET", "/orders/7", 200),
        ("GET", "/orders/7?tag=caf%C3%A9+au+lait", 200),
        ("GET", "/orders/seven", 400),
        ("GET", "/orders/7?status=late&status=early", 400),
        ("GET", "/orders/7?tag=a&tag=b&tag=c", 400),
        // Every refused field of a query is named in one answer.
        ("GET", "/orders/7?status=late&status=early&tag=a&tag=b&tag=c", 400),
        ("GET", "/", 200),
        ("GET", "/healthz", 200),
        ("GET", "/readyz", 200),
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

    const JSON: Option<&str> = Some("application/json");
    const FORM: Option<&str> = Some("application/x-www-form-urlencoded");
    let bodies: [(&str, &str, Option<&str>, &str, u16); 15] = [
        ("POST", "/orders", JSON, r#"{"item":"tea","quantity":2,"tags":["green"]}"#, 200),
        ("POST", "/orders", None, r#"{"item":"tea","quantity":2,"tags":[]}"#, 200),
        ("POST", "/orders", JSON, r#"{"item":"tea","quantity":"two","tags":[]}"#, 400),
        ("POST", "/orders", JSON, r#"{"item":"tea","quantity":11,"tags":[]}"#, 400),
        // Every refused field is named in one answer.
        ("POST", "/orders", JSON, r#"{"item":7,"quantity":"two","tags":[]}"#, 400),
        ("POST", "/orders", JSON, r#"{"item":"tea","quantity":2,"tags":[],"price":3}"#, 400),
        ("POST", "/orders", JSON, r#"{"item":"tea""#, 400),
        ("PUT", "/orders/7/form", FORM, "item=caf%C3%A9+au+lait&quantity=3", 200),
        ("PUT", "/orders/7/form", FORM, "item=tea&quantity=two", 400),
        ("PUT", "/orders/7/form", FORM, "item=tea&quantity=12", 400),
        ("PUT", "/orders/7/form", FORM, "item=tea&item=coffee&quantity=1", 400),
        // Every refused field of a form is named in one answer: one
        // missing and one outside its rule, and two of the wrong type.
        ("PUT", "/orders/7/form", FORM, "quantity=12", 400),
        ("PUT", "/orders/7/form", FORM, "item=tea&item=coffee&quantity=two", 400),
        ("PUT", "/orders/7/form", JSON, r#"{"item":"tea","quantity":1}"#, 415),
        ("DELETE", "/orders/7", None, "", 200),
    ];
    for (method, path, content_type, body, status) in bodies {
        let served = send(&served_addr, method, path, content_type, body);
        let built = send(&built_addr, method, path, content_type, body);
        assert_eq!(served.status, status, "`corvid serve` on {method} {path} {body}: {served:?}");
        assert_eq!(built.status, served.status, "{method} {path} {body}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{method} {path} {body}: corvid serve gave {served:?}, the built server {built:?}");
    }
    let form = send(&built_addr, "PUT", "/orders/7/form", FORM, "quantity=12");
    let form: serde_json::Value = serde_json::from_str(&form.body).expect("a JSON refusal");
    let named: Vec<&str> = form["refused"].as_array().expect("every refused field").iter().map(|entry| entry["path"].as_str().unwrap()).collect();
    assert_eq!(named, ["item", "quantity"], "{form}");
    // Each entry says which part of the request its value was sent in: a form is a body.
    assert_eq!((form["refused"][0]["in"].as_str(), form["refused"][1]["in"].as_str()), (Some("body"), Some("body")), "{form}");
    // `item` was not sent; `quantity` was sent and refused.
    assert_eq!((form["refused"][0]["missing"].as_bool(), form["refused"][1]["missing"].as_bool()), (Some(true), Some(false)), "{form}");
    // What was sent comes back as `value`, the text as typed; nothing was sent for `item`.
    assert_eq!((form["refused"][0].get("value"), &form["refused"][1]["value"]), (None, &serde_json::json!("12")), "{form}");
    // A list its rule refused as a whole is found as what was measured.
    let query = request(&built_addr, "GET", "/orders/7?status=late&status=early&tag=a&tag=b&tag=c");
    let query: serde_json::Value = serde_json::from_str(&query.body).expect("a JSON refusal");
    let tag = query["refused"].as_array().expect("every refused field").iter().find(|entry| entry["path"] == "tag").expect("the tag is refused").clone();
    assert_eq!(tag["found"], "a list of 3 items", "{query}");
    assert_eq!(tag["in"], "query", "{query}");
    assert_eq!(tag["value"], serde_json::json!(["a", "b", "c"]), "{query}");
    let every = send(&built_addr, "POST", "/orders", JSON, r#"{"item":7,"quantity":"two","tags":[]}"#);
    let every: serde_json::Value = serde_json::from_str(&every.body).expect("a JSON refusal");
    let paths: Vec<&str> = every["refused"].as_array().expect("every refused field").iter().map(|entry| entry["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["item", "quantity"], "{every}");
    assert_eq!(every["refused"][0]["in"], "body", "{every}");
    // A JSON body's value is the JSON itself: a number is a number, text is text.
    assert_eq!((&every["refused"][0]["value"], &every["refused"][1]["value"]), (&serde_json::json!(7), &serde_json::json!("two")), "{every}");
    // A path with routes for some methods: one it declares runs, another is 405.
    assert_eq!(request(&built_addr, "GET", "/orders").body, r#""every order""#);
    for addr in [&served_addr, &built_addr] {
        assert_eq!(request(addr, "PATCH", "/orders").status, 405, "{addr}");
    }
    // A body over the limit both servers read is refused by both.
    let oversized = format!(r#"{{"item":"{}","quantity":1,"tags":[]}}"#, "x".repeat(corvid_driver::request_limits::REQUEST_BODY_LIMIT_BYTES));
    for addr in [&served_addr, &built_addr] {
        assert_eq!(send(addr, "POST", "/orders", JSON, &oversized).status, 413, "{addr}");
    }

    let order = request(&built_addr, "GET", "/orders/7?status=late&tag=a&tag=b");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&order.body).unwrap(), serde_json::json!({ "id": 7, "status": "late", "tags": ["a", "b"] }));
    let page = request(&built_addr, "GET", "/");
    // A part of a page is sent as a whole page, named by its heading.
    assert!(page.body.starts_with("<!doctype html><html><head>") && page.body.contains("<title>Shop</title>"), "{page:?}");
    let notice = corvid_runtime::page_look::NOTICE_REGION;
    assert!(page.body.ends_with(&format!("<body><main>{notice}<h1>Shop</h1></main></body></html>")), "{page:?}");
    assert!(page.content_type.starts_with("text/html"), "{page:?}");
}

#[test]
fn a_route_native_code_cannot_run_yet_is_refused_at_build_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(
        dir.path(),
        r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

agent ticks() -> Stream<Int>:
    approve Follow(1)
    yield 1

traces: none

server hooks:
    route GET "/hooks" -> json String:
        return "ok"

    @approval(role: "reviewer", risk: "follow", data: "internal", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    route POST "/hooks" -> json Stream<Int> requires authenticated:
        return ticks()
"#,
    );
    let out = build_server(dir.path(), &source);
    assert!(!out.status.success(), "the build should refuse a stream behind `@approval`");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let said = format!("{stdout}{stderr}");
    assert!(said.contains("cannot be built as a server yet"), "{said}");
    assert!(said.contains("route `POST /hooks`"), "{said}");
    assert!(said.contains("a route behind `@approval` that answers a stream"), "{said}");
    assert!(said.contains("corvid serve"), "{said}");
    assert!(!said.contains("route `GET /hooks`"), "only the refused route is named: {said}");
}

/// `corvid serve` answers `POST /actions/<name>` for every action, with or
/// without a `server` block. A built server serves no action yet, so the
/// build refuses the program, naming each action, rather than produce a
/// server that answers 404, or its entry agent, where serve runs the action.
#[test]
fn each_request_to_a_built_server_is_a_run_named_in_the_answer_and_rooted_at_its_route() {
    let dir = tempfile::tempdir().expect("tempdir");
    let traces = tempfile::tempdir().expect("traces");
    let runs = traces.path().join("runs");
    let source = write_program(
        dir.path(),
        r#"
type Card:
    title: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server board:
    route POST "/cards" body Card -> json String:
        return "added " + body.title
"#,
    );
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (_server, addr) = start_built_with(dir.path(), &[("CORVID_TEST_TRACE_DIR", &runs)]);
    const JSON: Option<&str> = Some("application/json");

    let first = send(&addr, "POST", "/cards", JSON, r#"{"title":"Ship it"}"#);
    assert_eq!((first.status, first.body.as_str()), (200, r#""added Ship it""#), "{first:?}");
    let run = first.run.clone().unwrap_or_else(|| panic!("no Corvid-Run header: {first:?}"));
    let second = send(&addr, "POST", "/cards", JSON, r#"{"title":"Again"}"#);
    assert_ne!(Some(&run), second.run.as_ref(), "each request is a run of its own");
    // A refused request is a run too, named the same way.
    let refused = send(&addr, "POST", "/cards", JSON, r#"{"title":3}"#);
    assert_eq!(refused.status, 400, "{refused:?}");
    assert!(refused.run.is_some(), "a refused request names its run: {refused:?}");

    let trace_path = runs.join(format!("{run}.jsonl"));
    let trace = std::fs::read_to_string(&trace_path).unwrap_or_else(|e| panic!("{}: {e}", trace_path.display()));
    assert!(trace.contains("route.request") && trace.contains("/cards"), "the run names its route:\n{trace}");
    assert!(trace.contains("Ship it") && !trace.contains("Again"), "the run holds only its own request");
    let lineage = Command::new(corvid_bin()).args(["trace", "lineage", trace_path.to_str().unwrap()]).output().unwrap();
    let tree = String::from_utf8_lossy(&lineage.stdout);
    assert!(tree.contains("POST /cards"), "the lineage is rooted at the route, as under corvid serve:\n{tree}");
}

const TICKS: &str = r#"
type Tick:
    n: Int
    label: String

agent ticker() -> Stream<Tick>:
    yield Tick(1, "first")
    yield Tick(2, "second")
    yield Tick(3, "third")

agent no_ticks() -> Stream<Tick>:
    for n in [1, 2]:
        if n > 5:
            yield Tick(n, "never")

agent breaks(at: Int) -> Stream<Tick>:
    yield Tick(1, "first")
    xs = [1]
    yield Tick(xs[at], "unreachable")

agent forever() -> Stream<Tick>:
    n = 0
    while true:
        n = n + 1
        yield Tick(n, "again")

traces: none

server shop:
    route GET "/ticks" -> json Stream<Tick>:
        return ticker()

    route GET "/empty" -> json Stream<Tick>:
        return no_ticks()

    route GET "/breaks" -> json Stream<Tick>:
        return breaks(5)

    route GET "/forever" -> json Stream<Tick>:
        return forever()
"#;

/// The `(event, data)` pairs of a Server-Sent Events body, each `data`
/// parsed as JSON, skipping the lines of HTTP's chunked framing.
fn sse_events(body: &str) -> Vec<(String, serde_json::Value)> {
    let mut events = Vec::new();
    let mut name = String::from("message");
    for line in body.lines().map(|line| line.trim_end_matches('\r')) {
        if let Some(event) = line.strip_prefix("event: ") {
            name = event.to_string();
        } else if let Some(data) = line.strip_prefix("data: ") {
            let value = serde_json::from_str(data).unwrap_or_else(|e| panic!("data `{data}` is not JSON: {e}"));
            events.push((std::mem::replace(&mut name, String::from("message")), value));
        }
    }
    events
}

#[test]
fn a_built_server_streams_a_routes_items_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), TICKS);
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (_built_server, built_addr) = start_built(dir.path());
    let (served, port) = serve_support::serve_on_its_own_port(Command::new(corvid_bin()).arg("serve").arg("--for-tests").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path()));
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");

    for path in ["/ticks", "/empty", "/breaks"] {
        let served = request(&served_addr, "GET", path);
        let built = request(&built_addr, "GET", path);
        assert_eq!((served.status, built.status), (200, 200), "{path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(built.content_type.starts_with("text/event-stream"), "{path}: {built:?}");
        assert_eq!(sse_events(&built.body), sse_events(&served.body), "{path}: corvid serve gave\n{}\nthe built server\n{}", served.body, built.body);
    }
    let ticks = sse_events(&request(&built_addr, "GET", "/ticks").body);
    let names: Vec<&str> = ticks.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["chunk", "chunk", "chunk", "completed"]);
    assert_eq!(ticks[0].1, serde_json::json!({"n": 1, "label": "first"}));
    let breaks = sse_events(&request(&built_addr, "GET", "/breaks").body);
    assert_eq!(breaks.last().map(|(name, data)| (name.as_str(), data["error"].as_str())), Some(("failed", Some("handler_failed"))), "{breaks:?}");
}

#[cfg(unix)]
#[test]
fn a_client_that_leaves_a_built_servers_stream_stops_its_runner() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), TICKS);
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (_server, addr) = start_built(dir.path());
    let runner = dir.path().join("target").join("bin").join("shop-routes");
    let running = || {
        Command::new("pgrep").arg("-f").arg(runner.to_str().unwrap()).output().map(|out| !out.stdout.is_empty()).unwrap_or(false)
    };
    {
        let mut stream = TcpStream::connect(&addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        write!(stream, "GET /forever HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
        let mut first = [0u8; 512];
        let read = stream.read(&mut first).expect("the stream opens");
        assert!(String::from_utf8_lossy(&first[..read]).contains("200"), "{}", String::from_utf8_lossy(&first[..read]));
        assert!(running(), "the runner streams while the client reads");
    }
    let start = Instant::now();
    while running() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!running(), "the runner was stopped when its client left");
}

/// Every call to the mock model costs $0.30 (a thousand tokens each way at
/// $150 a million); a call to `slow` answers after two seconds; a streamed
/// answer comes in four-character pieces, so `explain`'s third piece passes
/// its two tokens, and `judge`'s third piece falls below its floor.
const STOPS: &str = r#"
model priced:
    input_cost_per_million: $150
    output_cost_per_million: $150

prompt answer(q: String) -> String:
    "Answer {q}."

prompt slow(q: String) -> String:
    "Answer {q} slowly."

prompt explain(topic: String) -> Stream<String>:
    with max_tokens 2
    """Explain {topic}"""

prompt judge(topic: String) -> Stream<String>:
    with min_confidence 0.6
    """Judge {topic}"""

@budget($0.50)
agent spending() -> Stream<String>:
    yield answer("one")
    yield answer("two")
    yield answer("three")

agent waiting() -> Stream<String>:
    yield "first"
    yield try slow("x") timeout 50

@budget($0.50)
agent spending_whole() -> String:
    first = answer("one")
    second = answer("two")
    return first + second

traces: none

server shop:
    route GET "/spending" -> json Stream<String>:
        return spending()

    route GET "/waiting" -> json Stream<String>:
        return waiting()

    route GET "/spent" -> json String:
        return spending_whole()

    route GET "/explain" -> json Stream<String>:
        return explain("tides")

    route GET "/judge" -> json Stream<String>:
        return judge("tides")
"#;

/// The mock model, priced by the program, as both servers read it.
const MOCK_MODEL: [(&str, &str); 7] = [
    ("CORVID_MODEL", "priced"),
    ("CORVID_TEST_MOCK_LLM", "1"),
    ("CORVID_TEST_MOCK_LLM_RESPONSE", "\"abcdefghijklmnop\""),
    ("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000"),
    ("CORVID_TEST_MOCK_LLM_LATENCY_MS", r#"{"slow": [2000]}"#),
    ("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4"),
    ("CORVID_TEST_MOCK_LLM_STREAM_CONFIDENCE", r#"{"judge": [0.9, 0.9, 0.3]}"#),
];

#[test]
fn a_built_servers_stream_stops_with_the_code_corvid_serve_gives_a_declared_limit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), STOPS);
    let built = build_server_for_tests(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (_built_server, built_addr) = start_built_with(dir.path(), &MOCK_MODEL);
    let mut serve = Command::new(corvid_bin());
    serve.arg("serve").arg("--for-tests").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path()).envs(MOCK_MODEL);
    let (served, port) = serve_support::serve_on_its_own_port(&mut serve);
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");

    for (path, code) in [
        ("/spending", "budget_exceeded"),
        ("/waiting", "handler_timeout"),
        ("/explain", "token_limit_exceeded"),
        ("/judge", "confidence_below_floor"),
    ] {
        let served = sse_events(&request(&served_addr, "GET", path).body);
        let built = sse_events(&request(&built_addr, "GET", path).body);
        assert_eq!(served.last().map(|(name, data)| (name.as_str(), data["error"].as_str())), Some(("failed", Some(code))), "{path}: corvid serve gave {served:?}");
        assert_eq!(built, served, "{path}: the built server gave {built:?}, corvid serve {served:?}");
    }
    // A route that answers whole stops on its budget with serve's status and code too.
    let served = request(&served_addr, "GET", "/spent");
    let built = request(&built_addr, "GET", "/spent");
    assert_eq!(served.status, 500, "{served:?}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&served.body).unwrap()["error"], "budget_exceeded", "{served:?}");
    assert_eq!(built.status, served.status, "corvid serve gave {served:?}, the built server {built:?}");
    assert!(same_body(&served, &built), "corvid serve gave {served:?}, the built server {built:?}");
}

/// A local OTLP/HTTP collector that takes `delay` to answer each POST, and
/// sends each request line and body to `seen` once it has.
fn slow_collector(delay: Duration) -> (u16, std::sync::mpsc::Receiver<(String, String)>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (seen, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let seen = seen.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap_or(0);
                let mut length = 0usize;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                std::thread::sleep(delay);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
                let _ = seen.send((request_line.trim().to_string(), String::from_utf8_lossy(&body).into_owned()));
            });
        }
    });
    (port, received)
}

#[test]
fn a_built_server_answers_before_its_run_reaches_a_slow_collector() {
    let dir = tempfile::tempdir().expect("tempdir");
    let traces = tempfile::tempdir().expect("traces");
    let source = write_program(
        dir.path(),
        r#"
type Card:
    title: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours
    export: otlp(env("CORVID_TEST_OTLP_NR5"))

server board:
    route POST "/cards" body Card -> json String:
        return "added " + body.title
"#,
    );
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (collector_port, received) = slow_collector(Duration::from_secs(3));
    let runs = traces.path().join("runs");
    let collector = format!("http://127.0.0.1:{collector_port}");
    let (_server, addr) = start_built_with(dir.path(), &[("CORVID_TEST_TRACE_DIR", runs.as_os_str()), ("CORVID_TEST_OTLP_NR5", std::ffi::OsStr::new(&collector))]);

    let asked = Instant::now();
    let answer = send(&addr, "POST", "/cards", Some("application/json"), r#"{"title":"Ship it"}"#);
    let waited = asked.elapsed();
    assert_eq!((answer.status, answer.body.as_str()), (200, r#""added Ship it""#), "{answer:?}");
    assert!(answer.run.is_some(), "the answer names its run: {answer:?}");
    assert!(waited < Duration::from_secs(2), "the answer waited {waited:?}, for the collector's three seconds");

    let (line, body) = received.recv_timeout(Duration::from_secs(30)).expect("the run still reaches the collector");
    assert!(line.starts_with("POST /v1/traces"), "{line}");
    assert!(body.contains("/cards"), "the exported run names its route: {body}");
}

#[test]
fn a_built_servers_start_up_checks_and_readiness_probes_are_not_runs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let traces = tempfile::tempdir().expect("traces");
    let source = write_program(
        dir.path(),
        r#"
type Card:
    title: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours
    export: otlp(env("CORVID_TEST_OTLP_NR5"))

server board:
    route POST "/cards" body Card -> json String:
        return "added " + body.title
"#,
    );
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (collector_port, received) = slow_collector(Duration::ZERO);
    let runs = traces.path().join("runs");
    let collector = format!("http://127.0.0.1:{collector_port}");
    let (_server, addr) = start_built_with(dir.path(), &[("CORVID_TEST_TRACE_DIR", runs.as_os_str()), ("CORVID_TEST_OTLP_NR5", std::ffi::OsStr::new(&collector))]);

    // A probe answers from the runner, as a check at start does; neither is
    // a run of the program.
    for _ in 0..3 {
        let probe = send(&addr, "GET", "/readyz", None, "");
        assert_eq!(probe.status, 200, "{probe:?}");
    }
    let answer = send(&addr, "POST", "/cards", Some("application/json"), r#"{"title":"Ship it"}"#);
    assert_eq!(answer.status, 200, "{answer:?}");

    // The request's run sends its trace and its metrics; nothing else is
    // sent.
    let (_, body) = received.recv_timeout(Duration::from_secs(30)).expect("the request's run reaches the collector");
    assert!(body.contains("/cards"), "the first thing the collector hears is the request's run: {body}");
    while let Ok((line, body)) = received.recv_timeout(Duration::from_secs(3)) {
        assert!(body.contains("/cards"), "the collector heard what was not the request's run: {line} {}", &body[..body.len().min(1500)]);
    }
    // The traces directory holds the request's run alone: the checks at
    // start and the probes left none.
    let kept: Vec<_> = std::fs::read_dir(&runs)
        .expect("the traces directory")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .collect();
    assert_eq!(kept.len(), 1, "one run, the request's: {kept:?}");
    let trace = std::fs::read_to_string(&kept[0]).expect("the run's trace");
    assert!(trace.contains("/cards"), "the run kept is the request's: {trace}");
}

const DESK: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

type Card:
    title: String

type Me:
    id: String
    tenant: String
    permissions: List<String>

agent feed(who: String) -> Stream<String>:
    yield "hello " + who

agent count(to: Int) -> Stream<Int>:
    yield to

traces: none

server desk:
    route GET "/me" -> json Me requires authenticated:
        return Me(actor.id, actor.tenant, actor.permissions)

    route POST "/cards" body Card -> json String requires permission("board.edit"):
        return "added " + body.title + " by " + actor.id

    route GET "/feed" -> json Stream<String> requires authenticated:
        return feed(actor.id)

    route GET "/count/{n: Int}" -> json Stream<Int>:
        return count(path.n)
"#;

/// A JSON request with `headers`, as [`send`] sends one.
fn send_as(addr: &str, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> Answer {
    send_typed_as(addr, method, path, "application/json", body, headers)
}

/// A request whose body is sent as `content_type`, with `headers`.
fn send_typed_as(addr: &str, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> Answer {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).expect("read timeout");
    let extra: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {content_type}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).expect("write request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read answer");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("status line");
    let header = |wanted: &str| head.lines().find_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, value)| value.trim().to_string()));
    Answer { status, content_type: header("content-type").unwrap_or_default().to_ascii_lowercase(), run: header("corvid-run"), cache_control: header("cache-control"), location: header("location"), body: body.to_string() }
}

#[test]
fn a_built_server_checks_a_signed_in_route_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), DESK);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let bob = serve_support::seed_actor_with(&data, "bob", None);
    let ana_without_csrf: Vec<(String, String)> = ana.iter().filter(|(name, _)| name != "X-CSRF-Token").cloned().collect();

    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let secret = std::ffi::OsStr::new(serve_support::CSRF_SECRET);
    // Signing in needs the provider's credentials, as under `corvid serve`.
    let (_built_server, built_addr) = start_built_with(
        dir.path(),
        &[
            ("CORVID_SERVE_DATA_DIR", data.as_os_str()),
            ("CORVID_CSRF_SECRET", secret),
            ("CORVID_OAUTH_GOOGLE_CLIENT_ID", std::ffi::OsStr::new("test-client-id")),
            ("CORVID_PUBLIC_URL", std::ffi::OsStr::new("http://127.0.0.1")),
            ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", std::ffi::OsStr::new("test-client-secret")),
        ],
    );
    let mut serve = Command::new(corvid_bin());
    serve
        .arg("serve").arg("--for-tests")
        .arg(&source)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .current_dir(dir.path())
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (served, port) = serve_support::serve_on_its_own_port(&mut serve);
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");

    let nobody: Vec<(String, String)> = Vec::new();
    let cases: [(&str, &str, &str, &[(String, String)], u16); 8] = [
        ("GET", "/me", "", &nobody, 401),
        ("GET", "/me", "", &ana, 200),
        ("POST", "/cards", r#"{"title":"Ship it"}"#, &nobody, 401),
        ("POST", "/cards", r#"{"title":"Ship it"}"#, &bob, 403),
        ("POST", "/cards", r#"{"title":"Ship it"}"#, &ana_without_csrf, 403),
        ("POST", "/cards", r#"{"title":"Ship it"}"#, &ana, 200),
        ("GET", "/feed", "", &nobody, 401),
        ("GET", "/count/seven", "", &nobody, 400),
    ];
    for (method, path, body, headers, status) in cases {
        let served = send_as(&served_addr, method, path, body, headers);
        let built = send_as(&built_addr, method, path, body, headers);
        assert_eq!(served.status, status, "`corvid serve` on {method} {path}: {served:?}");
        assert_eq!(built.status, served.status, "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
    }
    let me = send_as(&built_addr, "GET", "/me", "", &ana);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&me.body).unwrap(), serde_json::json!({ "id": "ana", "tenant": "public", "permissions": ["board.edit"] }));
    let feed = send_as(&built_addr, "GET", "/feed", "", &ana);
    assert_eq!(sse_events(&feed.body).first().map(|(_, data)| data.clone()), Some(serde_json::json!("hello ana")), "{feed:?}");
}

/// A program whose open routes ask who is signed in, if anyone.
const FRONT_DOOR: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

traces: none

server front:
    route GET "/" -> json String requires anyone:
        return match actor:
            Some(person) -> "signed in as " + person.id
            None -> "nobody"

    route POST "/wave" -> json String requires anyone:
        return match actor:
            Some(person) -> "wave from " + person.id
            None -> "wave from nobody"
"#;

/// On a route that lets anyone in, `actor` says who is signed in, if
/// anyone, on both servers: nobody, a signed-in person, and a signed-in
/// person whose changing request carries no CSRF token, which both refuse.
#[test]
fn a_built_server_tells_an_open_route_who_is_signed_in_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), FRONT_DOOR);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let ana_without_csrf: Vec<(String, String)> = ana.iter().filter(|(name, _)| name != "X-CSRF-Token").cloned().collect();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    let nobody: Vec<(String, String)> = Vec::new();
    let cases: [(&str, &str, &[(String, String)], u16, Option<&str>); 5] = [
        ("GET", "/", &nobody, 200, Some("nobody")),
        ("GET", "/", &ana, 200, Some("signed in as ana")),
        ("POST", "/wave", &nobody, 200, Some("wave from nobody")),
        ("POST", "/wave", &ana, 200, Some("wave from ana")),
        ("POST", "/wave", &ana_without_csrf, 403, None),
    ];
    for (method, path, headers, status, said) in cases {
        let served = send_as(&served_addr, method, path, "", headers);
        let built = send_as(&built_addr, method, path, "", headers);
        assert_eq!(served.status, status, "`corvid serve` on {method} {path}: {served:?}");
        assert_eq!(built.status, served.status, "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        if let Some(said) = said {
            assert_eq!(serde_json::from_str::<serde_json::Value>(&built.body).ok(), Some(serde_json::json!(said)), "{method} {path}: {built:?}");
        }
    }
}

/// A program that signs nobody in serves its open routes to everyone, and
/// its built server starts without a session store, as `corvid serve`
/// does: there is no session to read.
#[test]
fn a_built_server_that_signs_nobody_in_lets_everyone_through_its_open_routes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), "traces: none\n\nserver open:\n    route GET \"/\" -> json String requires anyone:\n        return \"hello\"\n");
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let (_built_server, built_addr) = start_built_with::<&str>(dir.path(), &[]);
    let answer = request(&built_addr, "GET", "/");
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&answer.body).ok(), Some(serde_json::json!("hello")), "{answer:?}");
}

#[test]
fn a_built_server_with_signed_in_routes_refuses_to_start_without_its_session_store() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), DESK);
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let binary = dir.path().join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" });
    let out = Command::new(&binary).env("CORVID_PORT", "0").env("CORVID_CSRF_SECRET", "secret").env_remove("CORVID_SERVE_DATA_DIR").env_remove("CORVID_SERVE_STATE").output().expect("run the built server");
    assert!(!out.status.success(), "the server must not start");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    // Where sessions are kept is the operator's choice, and both are named.
    assert!(said.contains("`CORVID_SERVE_DATA_DIR` is not set") && said.contains("`CORVID_SERVE_STATE=memory`"), "{said}");
}

/// A request's status, its `Location`, its `Set-Cookie`s and its body.
fn sign_in_request(addr: &str, method: &str, path: &str, headers: &[(String, String)]) -> (u16, Option<String>, Vec<String>, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).expect("read timeout");
    let extra: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n").expect("write request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read answer");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("status line");
    let values = |wanted: &str| -> Vec<String> {
        head.lines().filter_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, value)| value.trim().to_string())).collect()
    };
    (status, values("location").into_iter().next(), values("set-cookie"), body.to_string())
}

#[test]
fn a_built_server_answers_sign_in_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), DESK);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let env = [
        ("CORVID_SERVE_DATA_DIR", data.as_os_str()),
        ("CORVID_CSRF_SECRET", std::ffi::OsStr::new(serve_support::CSRF_SECRET)),
        ("CORVID_OAUTH_GOOGLE_CLIENT_ID", std::ffi::OsStr::new("test-client-id")),
        ("CORVID_PUBLIC_URL", std::ffi::OsStr::new("http://127.0.0.1")),
        ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", std::ffi::OsStr::new("test-client-secret")),
    ];
    let (_built_server, built_addr) = start_built_with(dir.path(), &env);
    let mut serve = Command::new(corvid_bin());
    serve.arg("serve").arg("--for-tests").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path()).envs(env);
    let (served, port) = serve_support::serve_on_its_own_port(&mut serve);
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");
    let nobody: Vec<(String, String)> = Vec::new();

    // The current session, signed out and signed in, and the callback's
    // refusals, answer alike.
    for (method, path, headers) in [
        ("GET", "/auth/session", &nobody),
        ("GET", "/auth/session", &ana),
        ("GET", "/auth/google/callback?error=access_denied", &nobody),
        ("GET", "/auth/google/callback", &nobody),
        ("GET", "/auth/nobody/login", &nobody),
        ("POST", "/auth/session", &nobody),
    ] {
        let served = sign_in_request(&served_addr, method, path, headers);
        let built = sign_in_request(&built_addr, method, path, headers);
        assert_eq!(built.0, served.0, "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        let (served_body, built_body) = (serde_json::from_str::<serde_json::Value>(&served.3).ok(), serde_json::from_str::<serde_json::Value>(&built.3).ok());
        assert!(served_body == built_body && (served_body.is_some() || served.3 == built.3), "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
    }
    let (status, _, _, body) = sign_in_request(&built_addr, "GET", "/auth/session", &ana);
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["actor"]["id"], "ana");
    // The session names the person's roles, so a page can show or hide
    // what they may do (readiness 156); both servers answer it alike, above.
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["actor"]["roles"], serde_json::json!(["editor"]));

    // Signing in starts at the provider, with this server's callback and a
    // state the store keeps for it.
    let (status, location, _, _) = sign_in_request(&built_addr, "GET", "/auth/google/login", &nobody);
    assert_eq!(status, 302);
    let location = location.expect("a redirect to the provider");
    assert!(location.starts_with("https://accounts.google.com/") && location.contains("state=") && location.contains("redirect_uri=http%3A%2F%2F127.0.0.1%2Fauth%2Fgoogle%2Fcallback"), "{location}");

    // The page to return to once signed in is kept alike by both servers,
    // in a cookie only the sign-in routes are sent; another site never is.
    for addr in [&served_addr, &built_addr] {
        let (status, _, cookies, _) = sign_in_request(addr, "GET", "/auth/google/login?next=%2Forders%2F7", &nobody);
        assert_eq!(status, 302);
        assert!(cookies.iter().any(|cookie| cookie.starts_with("corvid_return_to=%2Forders%2F7;") && cookie.contains("Path=/auth;")), "{addr}: {cookies:?}");
        let (_, _, cookies, _) = sign_in_request(addr, "GET", "/auth/google/login?next=%2F%2Fevil.example", &nobody);
        assert!(!cookies.iter().any(|cookie| cookie.starts_with("corvid_return_to=")), "{addr}: {cookies:?}");
    }

    // Signing out clears the cookie and revokes the session in the store
    // both servers read.
    let (status, location, cookies, _) = sign_in_request(&built_addr, "POST", "/auth/logout", &ana);
    assert_eq!((status, location.as_deref()), (302, Some("/")));
    assert!(cookies.iter().any(|cookie| cookie.starts_with("corvid_session=;") && cookie.contains("Max-Age=0")), "{cookies:?}");
    assert_eq!(sign_in_request(&served_addr, "GET", "/auth/session", &ana).0, 401, "the session is revoked for both servers");
}

#[test]
fn a_built_server_that_signs_people_in_refuses_to_start_without_a_providers_credentials() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), DESK);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let binary = dir.path().join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" });
    let out = Command::new(&binary)
        .env("CORVID_PORT", "0")
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .output()
        .expect("run the built server");
    assert!(!out.status.success(), "the server must not start");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("`CORVID_OAUTH_GOOGLE_CLIENT_ID` is not set") && said.contains("`CORVID_OAUTH_GOOGLE_CLIENT_SECRET` is not set"), "{said}");
}

/// A server missing several settings names every one in one plain
/// message, each as not set, never as a debug value, so one start tells
/// the operator all there is to set.
#[test]
fn a_built_server_names_every_missing_setting_at_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), DESK);
    let built = build_server(dir.path(), &source);
    assert!(built.status.success(), "server build failed:\n{}", String::from_utf8_lossy(&built.stderr));
    let binary = dir.path().join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" });
    let out = Command::new(&binary)
        .env("CORVID_PORT", "0")
        .env("CORVID_MAX_REQUESTS", "a-secret-looking-value")
        .env_remove("CORVID_SERVE_DATA_DIR")
        .env_remove("CORVID_SERVE_STATE")
        .env_remove("CORVID_CSRF_SECRET")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .output()
        .expect("run the built server");
    assert!(!out.status.success(), "the server must not start");
    let said = String::from_utf8_lossy(&out.stderr);
    for name in ["CORVID_SERVE_DATA_DIR", "CORVID_OAUTH_GOOGLE_CLIENT_ID", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET"] {
        assert_eq!(said.matches(&format!("`{name}` is not set")).count(), 1, "{name} named once: {said}");
    }
    // The CSRF secret is the one kept in the data directory when it is not
    // set, as under `corvid serve`, so it is not asked for.
    assert!(!said.contains("`CORVID_CSRF_SECRET` is not set"), "{said}");
    assert!(said.contains("`CORVID_MAX_REQUESTS` is not valid"), "{said}");
    assert!(!said.contains("a-secret-looking-value"), "a value is never shown: {said}");
    assert!(!said.contains("Custom {") && !said.contains("kind:"), "said in plain words: {said}");
}

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

type Move:
    card: Int
    to: String

action ping() -> String requires anyone:
    return "pong"

action rename(card: Int, title: String, by: Caller) -> String requires permission("board.edit"):
    return title + " by " + by.id

action move_card(move: Move, by: Caller) -> String requires permission("board.edit"):
    return move.to + " by " + by.id

action spend(amount: Int) -> Result<Int, String> requires authenticated:
    if amount > 10:
        return Err("too much")
    return Ok(amount)

action claim(card: Int) -> Result<Move, Conflict<Move>> requires authenticated:
    if card > 2:
        return Err(Taken(Move(card, "Done")))
    return Ok(Move(card, "Doing"))

action share(among: Int) -> Int requires authenticated:
    return 10 / among

action archive(card: Int, by: Caller) -> String requires permission("board.edit"):
    return "archived by " + by.id

action tidy(card: Int, by: Caller) -> String requires authenticated:
    return archive(card, by)

traces: none

agent main() -> String:
    return "board"
"#;

/// `corvid serve` and the built server of `source`, sharing the session
/// and activity stores under `data`.
fn both_servers(dir: &Path, source: &Path, data: &Path) -> ((ChildGuard, String), (ChildGuard, String)) {
    both_servers_with(dir, source, data, &[])
}

/// [`both_servers`], each started with `env` too.
fn both_servers_with(dir: &Path, source: &Path, data: &Path, env: &[(&str, &str)]) -> ((ChildGuard, String), (ChildGuard, String)) {
    // `env` may set a test switch, such as the mock model, which only a
    // server built for tests reads.
    let built = if env.is_empty() { build_server(dir, source) } else { build_server_for_tests(dir, source) };
    assert!(built.status.success(), "server build failed:\n{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    let secret = std::ffi::OsStr::new(serve_support::CSRF_SECRET);
    let mut built_env = vec![
        ("CORVID_SERVE_DATA_DIR", data.as_os_str()),
        ("CORVID_CSRF_SECRET", secret),
        ("CORVID_OAUTH_GOOGLE_CLIENT_ID", std::ffi::OsStr::new("test-client-id")),
        ("CORVID_PUBLIC_URL", std::ffi::OsStr::new("http://localhost")),
        ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", std::ffi::OsStr::new("test-client-secret")),
    ];
    built_env.extend(env.iter().map(|(name, value)| (*name, std::ffi::OsStr::new(*value))));
    let built = start_built_with(dir, &built_env);
    let mut serve = Command::new(corvid_bin());
    serve
        .envs(env.iter().copied())
        .arg("serve").arg("--for-tests")
        .arg(source)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .current_dir(dir)
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://localhost")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (served, port) = serve_support::serve_on_its_own_port(&mut serve);
    ((ChildGuard(served), format!("127.0.0.1:{port}")), built)
}

/// An activity entry without what differs between two calls of one action:
/// its id and its times.
fn entry_without_times(entry: &serde_json::Value) -> serde_json::Value {
    let mut entry = entry.clone();
    let fields = entry.as_object_mut().expect("an entry is an object");
    fields.remove("id");
    fields.remove("requested_ms");
    if let Some(execution) = fields.get_mut("execution").and_then(serde_json::Value::as_object_mut) {
        execution.remove("at_ms");
    }
    entry
}

#[test]
fn a_built_server_runs_an_action_and_records_it_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), BOARD);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let bob = serve_support::seed_actor_with(&data, "bob", None);
    let token = ana.iter().find(|(name, _)| name == "X-CSRF-Token").map(|(_, value)| value.clone()).expect("a CSRF token");
    let ana_without_csrf: Vec<(String, String)> = ana.iter().filter(|(name, _)| name != "X-CSRF-Token").cloned().collect();
    let mut ana_retrying = ana.clone();
    ana_retrying.push(("Idempotency-Key".into(), "attempt-1".into()));
    let nobody: Vec<(String, String)> = Vec::new();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    const JSON: &str = "application/json";
    const FORM: &str = "application/x-www-form-urlencoded";
    let form_with_token = format!("card=3&title=From+a+form&corvid_csrf={token}");
    // The path, how the body is sent, the body, the caller, the status, and
    // whether the call is recorded for its person.
    let cases: Vec<(&str, &str, &str, &[(String, String)], u16, bool)> = vec![
        ("/actions/ping", JSON, "", &nobody, 200, false),
        ("/actions/ping", JSON, r#"{"loud":true}"#, &nobody, 400, false),
        ("/actions/ping", "text/plain", "ping", &nobody, 415, false),
        ("/actions/rename", JSON, r#"{"card":3,"title":"Ship it"}"#, &nobody, 401, false),
        ("/actions/rename", JSON, r#"{"card":3,"title":"Ship it"}"#, &bob, 403, false),
        ("/actions/rename", JSON, r#"{"card":3,"title":"Ship it"}"#, &ana_without_csrf, 403, false),
        ("/actions/rename", JSON, r#"{"card":3,"title":"Ship it"}"#, &ana, 200, true),
        ("/actions/rename", JSON, r#"{"card":"three","title":"Ship it"}"#, &ana, 400, false),
        ("/actions/rename", JSON, r#"{"card":3}"#, &ana, 400, false),
        // Every refused parameter is named in one answer.
        ("/actions/rename", JSON, r#"{"card":"three","title":7}"#, &ana, 400, false),
        ("/actions/rename", JSON, r#"[3,"Ship it"]"#, &ana, 400, false),
        ("/actions/rename", JSON, r#"{"card":3"#, &ana, 400, false),
        ("/actions/rename", FORM, "card=3&title=From+a+form", &ana, 200, true),
        ("/actions/rename", FORM, &form_with_token, &ana_without_csrf, 200, true),
        ("/actions/rename", FORM, "card=three&title=From+a+form", &ana, 400, false),
        ("/actions/rename", FORM, "title=From+a+form", &ana, 400, false),
        // Every refused parameter of a form is named in one answer.
        ("/actions/rename", FORM, "card=three", &ana, 400, false),
        ("/actions/rename", JSON, r#"{"card":3,"title":"Again"}"#, &ana_retrying, 400, false),
        ("/actions/move_card", JSON, r#"{"card":3,"to":"Done"}"#, &ana, 200, true),
        ("/actions/move_card", JSON, r#"{"card":3}"#, &ana, 400, false),
        ("/actions/move_card", JSON, r#"{"card":3,"to":"Done","when":"now"}"#, &ana, 400, false),
        ("/actions/move_card", FORM, "card=3&to=Doing", &ana, 200, true),
        ("/actions/spend", JSON, r#"{"amount":5}"#, &ana, 200, true),
        ("/actions/spend", JSON, r#"{"amount":50}"#, &ana, 422, true),
        ("/actions/spend", JSON, r#"{"amount":5}"#, &bob, 200, false),
        // An action whose error is a conflict is answered 409 by both.
        ("/actions/claim", JSON, r#"{"card":1}"#, &ana, 200, true),
        ("/actions/claim", JSON, r#"{"card":3}"#, &ana, 409, true),
        // An action called by another holds the caller against its own
        // `requires`, whoever the first action admitted.
        ("/actions/tidy", JSON, r#"{"card":3}"#, &bob, 403, false),
        ("/actions/tidy", JSON, r#"{"card":3}"#, &ana, 200, true),
        ("/actions/share", JSON, r#"{"among":0}"#, &ana, 500, true),
    ];
    for (path, content_type, body, headers, status, _) in &cases {
        let served = send_typed_as(&served_addr, "POST", path, content_type, body, headers);
        let built = send_typed_as(&built_addr, "POST", path, content_type, body, headers);
        assert_eq!(served.status, *status, "`corvid serve` on {path} with {body}: {served:?}");
        assert_eq!(built.status, served.status, "{path} with {body}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{path} with {body}: corvid serve gave {served:?}, the built server {built:?}");
    }
    let every = send_typed_as(&built_addr, "POST", "/actions/rename", JSON, r#"{"card":"three","title":7}"#, &ana);
    let every: serde_json::Value = serde_json::from_str(&every.body).expect("a JSON refusal");
    let paths: Vec<&str> = every["refused"].as_array().expect("every refused parameter").iter().map(|entry| entry["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["card", "title"], "{every}");
    assert_eq!((every["refused"][0]["in"].as_str(), every["refused"][1]["in"].as_str()), (Some("body"), Some("body")), "{every}");
    // A parameter left out is told it is required, by the reader `corvid
    // serve` reads it with, never read as `null` and called the wrong type.
    let left_out = send_typed_as(&built_addr, "POST", "/actions/rename", JSON, r#"{"card":3}"#, &ana);
    let left_out: serde_json::Value = serde_json::from_str(&left_out.body).expect("a JSON refusal");
    let entry = &left_out["refused"][0];
    assert_eq!(left_out["parameter"].as_str(), Some("title"), "{left_out}");
    assert_eq!((entry["path"].as_str(), entry["message"].as_str(), entry["found"].as_str(), entry["missing"].as_bool()), (Some("title"), Some("Fill this in."), Some("nothing"), Some(true)), "{left_out}");

    // The person's record: both servers answer the same feed, and each
    // call the built server ran reads as the one `corvid serve` ran.
    let served_feed = send_as(&served_addr, "GET", "/__activity?limit=200", "", &ana);
    let built_feed = send_as(&built_addr, "GET", "/__activity?limit=200", "", &ana);
    assert_eq!((served_feed.status, built_feed.status), (200, 200), "{served_feed:?} {built_feed:?}");
    assert!(same_body(&served_feed, &built_feed), "corvid serve gave {served_feed:?}, the built server {built_feed:?}");
    assert_eq!(built_feed.cache_control, served_feed.cache_control);
    assert_eq!(built_feed.cache_control.as_deref(), Some("private, no-store"));
    let feed: serde_json::Value = serde_json::from_str(&built_feed.body).unwrap();
    let mut entries: Vec<serde_json::Value> = feed["activity"].as_array().unwrap().clone();
    entries.reverse();
    let recorded = cases.iter().filter(|case| case.5).count();
    assert_eq!(entries.len(), 2 * recorded, "each of ana's admitted calls is recorded once by each server: {entries:#?}");
    for pair in entries.chunks(2) {
        assert_eq!(entry_without_times(&pair[0]), entry_without_times(&pair[1]), "corvid serve recorded {:#?}, the built server {:#?}", pair[0], pair[1]);
        assert_ne!(pair[1]["execution"]["status"], "pending", "the built server ended its call's record: {:#?}", pair[1]);
    }
    let last = entries.last().unwrap();
    assert_eq!(last["action"], "share");
    assert_eq!(last["execution"]["status"], "failed", "{last:#?}");

    let id = entries[1]["id"].as_str().unwrap();
    let feed_cases: Vec<(String, &[(String, String)], u16)> = vec![
        (format!("/__activity/{id}"), &ana, 200),
        (format!("/__activity/{id}"), &bob, 404),
        ("/__activity/a999999".into(), &ana, 404),
        ("/__activity".into(), &nobody, 401),
        ("/__activity?limit=1".into(), &ana, 200),
        ("/__activity?limit=many".into(), &ana, 400),
    ];
    for (path, headers, status) in &feed_cases {
        let served = send_as(&served_addr, "GET", path, "", headers);
        let built = send_as(&built_addr, "GET", path, "", headers);
        assert_eq!(served.status, *status, "`corvid serve` on {path}: {served:?}");
        assert_eq!(built.status, served.status, "{path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{path}: corvid serve gave {served:?}, the built server {built:?}");
    }
    // Bob's own call is his alone.
    let bobs = send_as(&built_addr, "GET", "/__activity", "", &bob);
    let bobs: serde_json::Value = serde_json::from_str(&bobs.body).unwrap();
    let bobs = bobs["activity"].as_array().expect("a list");
    assert_eq!(bobs.len(), 4, "{bobs:#?}");
    // Newest first: the built server's record of the call `archive` refused.
    assert_eq!((bobs[0]["action"].as_str(), bobs[0]["execution"]["status"].as_str()), (Some("tidy"), Some("failed")), "{bobs:#?}");
    assert_eq!(entry_without_times(&bobs[0]), entry_without_times(&bobs[1]), "{bobs:#?}");
}

const SHARES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        viewer: "board.read"

type Split:
    people: Int

action spend(amount: Int) -> Result<Int, String> requires authenticated:
    if amount > 10:
        return Err("too much <for now>")
    return Ok(amount)

action share(among: Int) -> Int requires authenticated:
    return 10 / among

action settle(amount: Int) -> Int requires permission("board.edit"):
    return amount

traces: none

server shares:
    route GET "/" -> html:
        return "<h1>Shares</h1>"

    route POST "/split" form Split -> html:
        return (100 / body.people).to_string()

    route GET "/each/{people: Int}" -> json Int:
        return 100 / path.people

    route GET "/mine" -> json String requires authenticated:
        return "yours, " + actor.id

    route POST "/keep" form Split -> html requires authenticated:
        return body.people.to_string()

    route GET "/ledger" -> html requires permission("board.edit"):
        return "<h1>Ledger</h1>"

    route GET "/forms" -> html:
        return form_for("POST /keep", "Keep") + form_for("POST /split", Split(2), "Split") + button_for(settle, 3, "Settle") + address_for("GET /each/{people}", 4)
"#;

/// A person's browser, which lists `text/html`, is answered by a built
/// server as by `corvid serve`: a failure is a small page that says what
/// the JSON said, with the way back; nobody signed in is shown where to
/// sign in; a form posted to an action goes back to its page, or is shown
/// what happened. A caller that did not ask for a page keeps the JSON.
/// Every answer is compared whole: status, content type, `Location` and
/// body.
#[test]
fn a_browser_is_answered_alike_by_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), SHARES);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    const FORM: &str = "application/x-www-form-urlencoded";
    const JSON: &str = "application/json";
    let browser = vec![
        ("Accept".to_string(), "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8".to_string()),
        ("Referer".to_string(), "http://localhost/?from=form".to_string()),
    ];
    let script = vec![("Accept".to_string(), "*/*".to_string())];
    let signed_in = |headers: &[(String, String)]| [headers, &ana[..]].concat();
    // Signed in, with a role that does not grant what `settle` needs.
    let vic = serve_support::seed_actor(&data, "vic", "viewer");
    let without_the_permission = [&browser[..], &vic[..]].concat();
    let elsewhere = vec![browser[0].clone(), ("Referer".to_string(), "http://elsewhere.example/steal".to_string())];
    // A form posted from the page a refused form is drawn again on.
    let drawn_again = vec![browser[0].clone(), ("Referer".to_string(), "http://localhost/actions/spend".to_string())];
    // The page that refused them, reloaded: "Back" would answer the same.
    let reloading = [&[browser[0].clone(), ("Referer".to_string(), "http://localhost/ledger".to_string())][..], &vic[..]].concat();

    // What is asked, then the status, where the answer sends the browser,
    // and words its body holds.
    type Case<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str, Vec<(String, String)>, u16, Option<&'a str>, &'a [&'a str]);
    let cases: Vec<Case> = vec![
        // A route's failure as a page, and a form its types refuse as the form
        // again, with what to fix.
        ("a form whose route fails", "POST", "/split", FORM, "people=0", browser.clone(), 500, None, &["<!doctype html>", "<h1>Internal Server Error</h1>", "<a href=\"/?from=form\">Back</a>"]),
        ("a form the route refuses", "POST", "/split", FORM, "people=many", browser.clone(), 400, None, &["<h1>Split: one thing to fix</h1>", "Write a whole number.", "<form method=\"POST\" action=\"/split\""]),
        ("a link to a route that fails", "GET", "/each/0", JSON, "", browser.clone(), 500, None, &["<h1>Internal Server Error</h1>"]),
        ("a link the route refuses", "GET", "/each/many", JSON, "", browser.clone(), 400, None, &["<h1>Bad Request</h1>"]),
        // Failures the server makes with no handler run.
        ("a path nothing answers", "GET", "/nothing-here", JSON, "", browser.clone(), 404, None, &["<h1>Not Found</h1>", "<a href=\"/?from=form\">Back</a>"]),
        ("a method the path does not take", "POST", "/each/4", JSON, "", browser.clone(), 405, None, &["<h1>Method Not Allowed</h1>"]),
        // The way back is only ever this server's own page.
        ("a failure reached from another site", "GET", "/each/0", JSON, "", elsewhere, 500, None, &["<a href=\"/\">Back</a>"]),
        // Nobody signed in: loading a page goes to the one way to sign in;
        // a posted form is told where.
        ("a page nobody is signed in for", "GET", "/mine", JSON, "", browser.clone(), 303, Some("/auth/google/login?next=%2Fmine"), &[]),
        // The page it asked for, query and all, is where signing in returns.
        ("a page with a query nobody is signed in for", "GET", "/mine?tab=2", JSON, "", browser.clone(), 303, Some("/auth/google/login?next=%2Fmine%3Ftab%3D2"), &[]),
        ("a form nobody is signed in for", "POST", "/keep", FORM, "people=2", browser.clone(), 401, None, &["<h1>Sign in</h1>", "href=\"/auth/google/login?next=%2F%3Ffrom%3Dform\""]),
        // A form posted to an action.
        // Back to its page, with the mark that lets the page say it was sent.
        ("an action's form that ran", "POST", "/actions/spend", FORM, "amount=3", signed_in(&browser), 303, Some("/?from=form#corvid-done"), &[]),
        // A form drawn again after a refusal is posted from the address it
        // posts to, and says the page it was first on: that page is the
        // way back. It was the action's own address, which answers `405`.
        ("a corrected form that ran", "POST", "/actions/spend", FORM, "corvid_back=%2Fledger%3Fmonth%3D3&amount=3", signed_in(&drawn_again), 303, Some("/ledger?month=3#corvid-done"), &[]),
        ("a form from an action's address that names no page", "POST", "/actions/spend", FORM, "amount=3", signed_in(&drawn_again), 303, Some("/#corvid-done"), &[]),
        ("a form on a page cannot choose where its sender goes", "POST", "/actions/spend", FORM, "corvid_back=%2Fledger&amount=3", signed_in(&browser), 303, Some("/?from=form#corvid-done"), &[]),
        ("an action's form that returned an error", "POST", "/actions/spend", FORM, "amount=30", signed_in(&browser), 422, None, &["<h1>Spend returned an error</h1>", "too much &lt;for now&gt;"]),
        ("an action's form that failed", "POST", "/actions/share", FORM, "among=0", signed_in(&browser), 500, None, &["<h1>Share did not run</h1>"]),
        ("an action's form nobody is signed in for", "POST", "/actions/spend", FORM, "amount=3", browser.clone(), 401, None, &["<h1>Sign in to continue</h1>", "Spend needs you to be signed in."]),
        // The page names the permission the action needs, which both
        // servers read from the action's `requires`.
        // A page the person may not open says why, offers to sign in as
        // someone else, and leads back somewhere other than itself.
        ("a page the person may not open", "GET", "/ledger", JSON, "", reloading, 403, None, &["<h1>You cannot open this page</h1>", "href=\"/auth/google/login?next=%2Fledger\">Sign in as someone else</a>", "<a href=\"/\">Back</a>"]),
        ("an action's form the person may not post", "POST", "/actions/settle", FORM, "amount=3", without_the_permission, 403, None, &["<h1>You cannot do this</h1>", "Settle needs the permission board.edit, which your account does not have."]),
        // Successes that are not an action's form are untouched.
        ("a page", "GET", "/", JSON, "", browser.clone(), 200, None, &["<h1>Shares</h1>"]),
        // Forms, a button and an address, drawn by each server.
        ("a page of forms", "GET", "/forms", JSON, "", browser.clone(), 200, None, &["action=\"/keep\"", "action=\"/split\"", "name=\"people\" value=\"2\"", "name=\"amount\" value=\"3\"", "/each/4"]),
        ("a link to a route that answers", "GET", "/each/4", JSON, "", browser.clone(), 200, None, &["25"]),
        ("a signed-in page", "GET", "/mine", JSON, "", signed_in(&browser), 200, None, &["yours, ana"]),
        // A caller that did not ask for a page keeps the JSON.
        ("a script's failed post", "POST", "/split", FORM, "people=0", script.clone(), 500, None, &["\"error\""]),
        ("a script's action form", "POST", "/actions/spend", FORM, "amount=30", signed_in(&script), 422, None, &["\"err\""]),
        ("a caller that names no type", "GET", "/nothing-here", JSON, "", Vec::new(), 404, None, &["\"error\""]),
        ("a script nobody is signed in for", "GET", "/mine", JSON, "", script.clone(), 401, None, &["\"error\""]),
    ];
    for (what, method, path, content_type, body, headers, status, location, words) in &cases {
        let served = send_typed_as(&served_addr, method, path, content_type, body, headers);
        let built = send_typed_as(&built_addr, method, path, content_type, body, headers);
        assert_eq!((served.status, served.location.as_deref()), (*status, *location), "{what}: `corvid serve` gave {served:?}");
        for word in *words {
            assert!(served.body.contains(word), "{what}: `corvid serve` does not say `{word}`: {served:?}");
        }
        assert_eq!(
            (built.status, &built.content_type, &built.location),
            (served.status, &served.content_type, &served.location),
            "{what}: corvid serve gave {served:?}, the built server {built:?}"
        );
        assert!(same_body(&served, &built), "{what}: corvid serve gave {served:?}, the built server {built:?}");
    }

    // A form an action refuses comes back from both holding what was typed,
    // drawn by the one answer in `corvid_runtime::refused_form`.
    let refused = |addr: &str| send_typed_as(addr, "POST", "/actions/spend", FORM, "amount=many", &signed_in(&browser));
    let (served, built) = (refused(&served_addr), refused(&built_addr));
    assert_eq!(served.status, 400, "{served:?}");
    assert!(served.body.contains("<h1>Spend: one thing to fix</h1>"), "{served:?}");
    assert!(served.body.contains("name=\"amount\" value=\"many\"") && served.body.contains("<a href=\"#corvid-field-amount\">Amount: "), "{served:?}");
    assert_eq!((built.status, &built.content_type, &built.location), (served.status, &served.content_type, &served.location), "a refused form: {built:?}");
    assert!(same_body(&served, &built), "a refused form: corvid serve gave {served:?}, the built server {built:?}");
    // A form past the largest body either server reads is still refused as
    // too large: keeping a form to draw it again never reads past the limit.
    let too_large = format!("amount={}", "9".repeat(corvid_driver::request_limits::REQUEST_BODY_LIMIT_BYTES));
    let (served, built) = (
        send_typed_as(&served_addr, "POST", "/actions/spend", FORM, &too_large, &signed_in(&browser)),
        send_typed_as(&built_addr, "POST", "/actions/spend", FORM, &too_large, &signed_in(&browser)),
    );
    assert_eq!(served.status, 413, "{served:?}");
    assert_eq!(built.status, served.status, "a form too large: corvid serve gave {served:?}, the built server {built:?}");

    // The look every one of those pages links is sent by both.
    let look = corvid_runtime::page_look::LOOK_PATH;
    let page = send_typed_as(&built_addr, "POST", "/split", FORM, "people=0", &browser);
    assert!(page.body.contains(&format!("href=\"{look}\"")), "{page:?}");
    let served = request(&served_addr, "GET", look);
    let built = request(&built_addr, "GET", look);
    assert_eq!((served.status, served.content_type.as_str()), (200, "text/css; charset=utf-8"), "{:?}", served.status);
    assert_eq!((built.status, &built.content_type, &built.body), (served.status, &served.content_type, &served.body), "the stylesheet");
    assert_eq!(built.body, corvid_runtime::page_look::LOOK_CSS);

    // The script that sends a page's forms, which fills a signed-in
    // person's CSRF token, is sent by both, the same bytes at the same
    // address. Without it a built server's forms were refused.
    let forms = corvid_runtime::page_forms::FORMS_SCRIPT_PATH;
    let served = request(&served_addr, "GET", forms);
    let built = request(&built_addr, "GET", forms);
    assert_eq!(served.status, 200, "{served:?}");
    assert_eq!((built.status, &built.content_type, &built.body), (served.status, &served.content_type, &served.body), "the forms script");
    // And every module it imports: a browser runs none of the script when
    // one of them cannot be fetched.
    for (name, module) in corvid_runtime::page_forms::FORMS_SCRIPT_IMPORTS {
        let path = format!("/target/wasm/{name}");
        let served = request(&served_addr, "GET", &path);
        let built = request(&built_addr, "GET", &path);
        assert_eq!(served.status, 200, "{name}: {served:?}");
        assert_eq!((built.status, &built.content_type, &built.body), (served.status, &served.content_type, &served.body), "{name}");
        assert_eq!(built.body, *module, "{name}: the built server sends the shared bytes");
    }
}

// The pages are written out, with the marks `std:ui`'s `ui.accent` and
// `ui.corners` write, because `std:ui` itself is not built as native code
// yet (its `join` on a list of strings is refused at build).
const LOOKS: &str = r##"traces: none

server pages:
    route GET "/plain" -> html:
        return "<!doctype html><html><head><title>Plain</title></head><body><h1>Plain</h1></body></html>"

    route GET "/ours" -> html:
        return "<!doctype html><html><head><title>Ours</title></head><body><span hidden data-corvid-look=\"accent\" data-value=\"#7c3aed\"></span><span hidden data-corvid-look=\"corners\" data-value=\"6\"></span><span hidden data-corvid-look=\"typeface\" data-value=\"IBM Plex Sans\"></span><h1>Ours</h1></body></html>"

    route GET "/own" -> html:
        return "<!doctype html><html><head><style>h1 { color: teal }</style></head><body><h1>Own</h1></body></html>"

    route GET "/not-a-colour" -> html:
        return "<!doctype html><html><head><title>Bad</title></head><body><span hidden data-corvid-look=\"accent\" data-value=\"purple-ish\"></span></body></html>"

    route GET "/too-round" -> html:
        return "<!doctype html><html><head><title>Bad</title></head><body><span hidden data-corvid-look=\"corners\" data-value=\"400\"></span></body></html>"
"##;

/// A page the program answers carries Corvid's look from a built server as
/// from `corvid serve`: the stylesheet's link, and the values the page
/// declares. A page with styling of its own is left as written. A value
/// Corvid cannot use fails the request by name; the page is not sent with
/// the default in its place.
#[test]
fn a_built_server_gives_a_page_the_look_corvid_serve_gives_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), LOOKS);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);
    let link = format!("href=\"{}\"", corvid_runtime::page_look::LOOK_PATH);
    for (path, status, words) in [
        ("/plain", 200, vec![link.as_str(), "<h1>Plain</h1>"]),
        ("/ours", 200, vec![link.as_str(), "--accent:#7c3aed", "--radius:6px", "IBM Plex Sans"]),
        ("/own", 200, vec!["h1 { color: teal }"]),
        ("/not-a-colour", 500, vec!["This page could not be shown", "`ui.accent(\"purple-ish\")`"]),
        ("/too-round", 500, vec!["`ui.corners(400)`"]),
    ] {
        let served = request(&served_addr, "GET", path);
        let built = request(&built_addr, "GET", path);
        assert_eq!(served.status, status, "{path}: `corvid serve` gave {served:?}");
        for word in words {
            assert!(served.body.contains(word), "{path}: `corvid serve` does not say `{word}`: {served:?}");
        }
        assert_eq!(
            (built.status, &built.content_type, &built.body),
            (served.status, &served.content_type, &served.body),
            "{path}: the built server answers as `corvid serve` does"
        );
    }
    let own = request(&built_addr, "GET", "/own");
    assert!(!own.body.contains(&link), "a page with its own styling keeps it: {own:?}");
}

const ICONS: &str = r#"traces: none

server shop:
    route GET "/" -> html:
        return "<!doctype html><html><head><title>Shop</title></head><body><h1>Shop</h1></body></html>"

    route GET "/styled" -> html:
        return "<!doctype html><html><head><style>h1 { color: teal }</style></head><body><h1>Styled</h1></body></html>"

    route GET "/own" -> html:
        return "<!doctype html><html><head><link rel=\"icon\" href=\"/mark.png\"></head><body>Ours</body></html>"
"#;

const OWN_FAVICON: &str = r#"traces: none

server shop:
    route GET "/favicon.ico" -> html:
        return "the author's icon"
"#;

/// Every app has an icon (docs/proposals/every-app-has-an-icon.md), from a
/// built server as from `corvid serve`: a page that names none links the
/// Corvid mark, whatever its styling; both addresses answer the mark; a
/// page with its own icon keeps it; and a program that declares
/// `/favicon.ico` answers it itself.
#[test]
fn every_app_has_an_icon_from_both_servers() {
    use corvid_runtime::page_icon::{FAVICON_PATH, ICON_LINK, ICON_PATH, ICON_SVG, ICON_TYPE};
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), ICONS);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);
    for (path, linked) in [("/", true), ("/styled", true), ("/own", false)] {
        let served = request(&served_addr, "GET", path);
        let built = request(&built_addr, "GET", path);
        assert_eq!((served.status, served.body.contains(ICON_LINK)), (200, linked), "{path}: `corvid serve` gave {served:?}");
        assert_eq!((built.status, &built.content_type, &built.body), (served.status, &served.content_type, &served.body), "{path}");
    }
    let own = request(&served_addr, "GET", "/own");
    assert_eq!(own.body.matches("rel=\"icon\"").count(), 1, "the author's icon is the only one: {own:?}");
    for path in [ICON_PATH, FAVICON_PATH] {
        let served = request(&served_addr, "GET", path);
        let built = request(&built_addr, "GET", path);
        assert_eq!((served.status, served.content_type.as_str(), served.body.as_str()), (200, ICON_TYPE, ICON_SVG), "{path}: `corvid serve`");
        assert_eq!((built.status, &built.content_type, &built.body), (served.status, &served.content_type, &served.body), "{path}");
    }

    // A program that answers `/favicon.ico` itself is answered by it.
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), OWN_FAVICON);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);
    for (server, addr) in [("corvid serve", &served_addr), ("the built server", &built_addr)] {
        let answer = request(addr, "GET", FAVICON_PATH);
        // Its text is a part of a page, sent as a whole page.
        assert_eq!(answer.status, 200, "{server}: {answer:?}");
        let notice = corvid_runtime::page_look::NOTICE_REGION;
        assert!(answer.body.ends_with(&format!("<body><main>{notice}the author's icon</main></body></html>")), "{server}: {answer:?}");
    }
}

const UI_PAGES: &str = r#"import "std:ui" as ui

traces: none

server pages:
    route GET "/plain" -> html:
        return ui.page("Plain", [ui.h1("Plain"), ui.paragraph([ui.text("No styling "), ui.text("was written.")])])

    route GET "/own" -> html:
        return ui.styled_page("en", "Own", "body { color: rebeccapurple }", [ui.text("The author's look.")])

    route GET "/none" -> html:
        return ui.styled_page("en", "None", "", [ui.text("No look at all.")])
"#;

/// A page written with Corvid's own interface library, `std:ui`, is built
/// into a server and answered exactly as `corvid serve` answers it: the
/// same status, type and page, with Corvid's look or the author's own.
#[test]
fn a_built_server_answers_a_std_ui_page_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), UI_PAGES);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);
    for (path, words) in [
        // `ui.text` inside `ui.paragraph` is written inline: one paragraph,
        // never a paragraph inside a paragraph, which a browser breaks
        // apart (readiness 196).
        ("/plain", vec!["<h1>Plain</h1>", "<p>No styling was written.</p>"]),
        // A page whose content has no top-level heading is named by its
        // title, so a screen reader can jump to it.
        ("/own", vec!["rebeccapurple", "<main><h1>Own</h1>", "The author's look."]),
        ("/none", vec!["<main><h1>None</h1>", "No look at all."]),
    ] {
        let served = request(&served_addr, "GET", path);
        let built = request(&built_addr, "GET", path);
        assert_eq!(served.status, 200, "{path}: `corvid serve` gave {served:?}");
        for word in words {
            assert!(served.body.contains(word), "{path}: `corvid serve` does not say `{word}`: {served:?}");
        }
        // A page with its own heading gets no second one.
        assert_eq!(served.body.matches("<h1").count(), 1, "{path}: one top-level heading: {served:?}");
        assert_eq!(
            (built.status, &built.content_type, &built.body),
            (served.status, &served.content_type, &served.body),
            "{path}: the built server answers as `corvid serve` does"
        );
    }
}

const BOOKS: &str = r#"import "std:ui" as ui

type Book:
    title: String where len_between(1, 80)
    author: String where len_between(1, 80)

traces: none

server library:
    route POST "/books" form Book -> html:
        return ui.page("Added", [ui.text(body.title)])
"#;

/// A form a route reads, refused for a value, comes back to a person's
/// browser as an action's form does: the route's form again, holding what
/// was typed, the refused field marked with its sentence, the same page
/// from `corvid serve` and a built server. A program asking for JSON is
/// answered the refusal as before.
#[test]
fn a_refused_route_form_comes_back_alike_from_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), BOOKS);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);
    const FORM: &str = "application/x-www-form-urlencoded";
    let posted = "title=&author=Jane+%3CA%3E";
    let browser = [("Accept".to_string(), "text/html,application/xhtml+xml".to_string())];
    let served = send_typed_as(&served_addr, "POST", "/books", FORM, posted, &browser);
    let built = send_typed_as(&built_addr, "POST", "/books", FORM, posted, &browser);
    assert_eq!(served.status, 400, "{served:?}");
    assert!(served.content_type.starts_with("text/html"), "{served:?}");
    for words in [
        "<h1>Book: one thing to fix</h1>",
        r##"<a href="#corvid-field-title">"##,
        r#"<form method="POST" action="/books""#,
        r#"aria-invalid="true""#,
        "autofocus",
        // What was typed is held, escaped.
        r#"name="author" value="Jane &lt;A&gt;""#,
        r#"<a href="/">Back</a>"#,
    ] {
        assert!(served.body.contains(words), "`corvid serve` does not say `{words}`: {}", served.body);
    }
    assert!(!served.body.contains("form param"), "no internal wording: {}", served.body);
    assert_eq!(
        (built.status, &built.content_type, &built.body),
        (served.status, &served.content_type, &served.body),
        "the built server brings the form back as `corvid serve` does"
    );

    let program = [("Accept".to_string(), "application/json".to_string())];
    let served = send_typed_as(&served_addr, "POST", "/books", FORM, posted, &program);
    let built = send_typed_as(&built_addr, "POST", "/books", FORM, posted, &program);
    assert_eq!((served.status, built.status), (400, 400), "{served:?} {built:?}");
    let refusal: serde_json::Value = serde_json::from_str(&served.body).expect("JSON");
    assert_eq!(refusal["refused"][0]["path"], "title", "{refusal}");
    assert!(same_body(&served, &built), "corvid serve gave {served:?}, the built server {built:?}");
}

#[test]
fn an_action_a_built_server_cannot_serve_yet_is_refused_at_build_by_name() {
    let source = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

agent tick() -> Stream<String>:
    yield "one"

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe(column: Int) -> Int requires authenticated:
    approve Wipe(column)
    return column

action watch() -> Stream<String> requires anyone:
    return tick()

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action follow(column: Int) -> Stream<String> requires authenticated:
    approve Follow(column)
    return tick()

action ping() -> String requires anyone:
    return "pong"

prompt summarize(text: String) -> String:
    with batch
    "Summarize {text}."

action digest(text: String) -> String requires authenticated:
    return summarize(text)

traces: none

server board:
    retries answered for: 1 hours

    route GET "/hooks" -> json String:
        return "ok"
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_program(dir.path(), source);
    let out = build_server(dir.path(), &path);
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "the build should refuse: {said}");
    assert!(said.contains("cannot be built as a server yet"), "{said}");
    // A built server streams an action's answer as `corvid serve` does.
    assert!(!said.contains("action `watch`"), "an action that answers a stream is served: {said}");
    assert!(said.contains("action `follow`: an action behind `@approval` that answers a stream runs under `corvid serve` only for now"), "{said}");
    // A built server serves an action behind `@approval` as `corvid serve`
    // does, so it is not refused.
    assert!(!said.contains("action `wipe`"), "an action behind `@approval` is served: {said}");
    // A built server answers retried calls once, as `corvid serve` does.
    assert!(!said.contains("retries answered for"), "a program that keeps answers for retries is served: {said}");
    assert!(said.contains("action `digest`: it runs as a durable job, called for a run receipt, which is given under `corvid serve` only for now"), "{said}");
    // What `corvid serve` runs is pointed to it.
    let follow = said.split("[E1002]").find(|refusal| refusal.contains("action `follow`")).expect("follow is refused");
    assert!(follow.contains("serve it with `corvid serve`, which runs it as written"), "{follow}");
    assert!(!said.contains("action `ping`"), "an action a built server serves is not refused: {said}");
    assert!(!dir.path().join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" }).exists(), "no server is built");
}

/// Neither server takes a file in an action yet, so a program whose
/// action does is refused by name, with the sentence the checker and the
/// built server share, not with an internal error, and is not sent to
/// `corvid serve`, which does not take it either.
#[test]
fn an_action_that_takes_a_file_is_refused_by_name() {
    let source = r#"
type Scan:
    @upload(max_bytes: 32, mime: "text/csv")
    sheet: Upload<Csv>

action scan(new: Scan) -> Int requires anyone:
    return new.sheet.size()

traces: none

server files:
    timeout: 30s
    route GET "/hooks" -> json String:
        return "ok"
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_program(dir.path(), source);
    let out = build_server(dir.path(), &path);
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "the build should refuse: {said}");
    assert!(said.contains("an action does not take a file on either server yet; a route that takes `body Upload<Format>` does"), "{said}");
    assert!(!said.contains("internal compiler error"), "{said}");
    assert!(!said.contains("corvid serve"), "{said}");
}

/// A built server serves a `live` route that lets anyone watch. One that
/// requires a signed-in caller, and a program with both a live route and
/// an action, are refused by name until their slices ship
/// (`docs/proposals/live-routes-in-a-built-server.md`).
const PATIENCE: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

model priced:
    input_cost_per_million: $150
    output_cost_per_million: $150

prompt answer(q: String) -> String:
    "Answer {q}."

prompt slow(q: String) -> String:
    "Answer {q} slowly."

@budget($0.50)
agent spending_whole() -> String:
    first = answer("one")
    second = answer("two")
    return first + second

action spend() -> String requires authenticated:
    return spending_whole()

action hurry() -> String requires authenticated:
    return try slow("x") timeout 50

action wait() -> String requires authenticated:
    return slow("x")

traces: none

agent main() -> String:
    return "patience"
"#;

/// A call that does not answer is ended on its person's record with the
/// sentence its caller was given: a limit the program declared, as `corvid
/// serve` records it, and a run the built server stopped for running past
/// the server's own time.
#[test]
fn a_built_server_ends_the_record_of_an_action_that_did_not_answer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), PATIENCE);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    // The server's own time is far from both a call that needs no model
    // time and the slow model's answer, so a slow machine, where starting
    // and ending a runner takes longer, reads the same as a fast one. A
    // later entry for the same variable wins.
    let mut env: Vec<(&str, &str)> = MOCK_MODEL.to_vec();
    env.push(("CORVID_HANDLER_TIMEOUT_MS", "8000"));
    env.push(("CORVID_TEST_MOCK_LLM_LATENCY_MS", r#"{"slow": [30000]}"#));
    let ((_served, served_addr), (_built, built_addr)) = both_servers_with(dir.path(), &source, &data, &env);

    for (path, code) in [("/actions/spend", "budget_exceeded"), ("/actions/hurry", "handler_timeout")] {
        let served = send_as(&served_addr, "POST", path, "{}", &ana);
        let built = send_as(&built_addr, "POST", path, "{}", &ana);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&served.body).unwrap()["error"], code, "`corvid serve` on {path}: {served:?}");
        assert_eq!(built.status, served.status, "{path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{path}: corvid serve gave {served:?}, the built server {built:?}");
    }
    // The built server stops a run that passes its own time, and ends the
    // call's record itself: the runner was stopped before it could.
    let stopped = send_as(&built_addr, "POST", "/actions/wait", "{}", &ana);
    assert_eq!(stopped.status, 504, "{stopped:?}");
    let detail = serde_json::from_str::<serde_json::Value>(&stopped.body).unwrap()["detail"].clone();

    let feed = send_as(&built_addr, "GET", "/__activity", "", &ana);
    let feed: serde_json::Value = serde_json::from_str(&feed.body).unwrap();
    let entries = feed["activity"].as_array().expect("a list");
    assert_eq!(entries.len(), 5, "{entries:#?}");
    assert_eq!(entries[0]["action"], "wait");
    assert_eq!(entries[0]["execution"]["status"], "failed", "{entries:#?}");
    assert_eq!(entries[0]["execution"]["error"]["public"], detail, "the record carries the sentence the caller was given: {entries:#?}");
    // Each declared limit reads the same from both servers.
    for pair in entries[1..].chunks(2) {
        assert_eq!(entry_without_times(&pair[0]), entry_without_times(&pair[1]), "the built server recorded {:#?}, corvid serve {:#?}", pair[0], pair[1]);
        assert_eq!(pair[0]["execution"]["status"], "failed", "{pair:#?}");
    }
}

/// A program that signs no one in has no person to show a feed to: both
/// servers say so, and run its open actions.
#[test]
fn a_built_server_without_sign_in_runs_open_actions_and_has_no_feed() {
    let source = r#"
action ping() -> String requires anyone:
    return "pong"

action echo(text: String) -> String requires anyone:
    return text

traces: none

agent main() -> String:
    return "hello"
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_program(dir.path(), source);
    let built = build_server(dir.path(), &path);
    assert!(built.status.success(), "server build failed:\n{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    let (_built, built_addr) = start_built(dir.path());
    let mut serve = Command::new(corvid_bin());
    serve.arg("serve").arg("--for-tests").arg(&path).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path());
    let (served, port) = serve_support::serve_on_its_own_port(&mut serve);
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");
    for (method, path, body, status) in [
        ("POST", "/actions/ping", "", 200),
        ("POST", "/actions/echo", r#"{"text":"hello"}"#, 200),
        ("POST", "/actions/echo", r#"{"text":7}"#, 400),
        ("GET", "/__activity", "", 401),
        ("GET", "/__activity/a1", "", 401),
        ("POST", "/actions/missing", "{}", 404),
    ] {
        let served = send_as(&served_addr, method, path, body, &[]);
        let built = send_as(&built_addr, method, path, body, &[]);
        assert_eq!(served.status, status, "`corvid serve` on {method} {path}: {served:?}");
        assert_eq!(built.status, served.status, "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        if status != 404 {
            assert!(same_body(&served, &built), "{method} {path}: corvid serve gave {served:?}, the built server {built:?}");
        }
    }
}

const GRANTED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action pin_card(card: Int, by: Caller) -> String requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    return by.id + " pinned it"

action tag_card(card: Int) -> Int requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return card

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

traces: none

agent main() -> String:
    return "board"
"#;

/// An assistant presenting a person's grant calls an action on a built
/// server as it does under `corvid serve`: checked by the same grant, run
/// as the person, and recorded as the assistant's.
#[test]
fn a_built_server_runs_an_action_for_an_assistant_with_a_grant_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), GRANTED);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    // The person makes the grant where grants are made, under `corvid
    // serve`; both servers read it from the one store.
    let made = send_as(
        &served_addr,
        "POST",
        "/__delegations",
        r#"{"label":"Desk assistant","actions":[{"action":"pin_card","mode":"allow"},{"action":"tag_card","mode":"confirm"}],"expires_in_secs":3600}"#,
        &ana,
    );
    assert_eq!(made.status, 201, "{made:?}");
    let made: serde_json::Value = serde_json::from_str(&made.body).unwrap();
    let id = made["id"].as_str().unwrap().to_string();
    let assistant = vec![("Authorization".to_string(), format!("Bearer {}", made["token"].as_str().unwrap()))];
    let stranger = vec![("Authorization".to_string(), "Bearer not-a-grant".to_string())];

    let cases: [(&str, &[(String, String)], u16); 3] = [
        ("/actions/pin_card", &assistant, 200),
        ("/actions/hide_card", &assistant, 403),
        ("/actions/pin_card", &stranger, 401),
    ];
    for (path, headers, status) in cases {
        let served = send_as(&served_addr, "POST", path, r#"{"card":7}"#, headers);
        let built = send_as(&built_addr, "POST", path, r#"{"card":7}"#, headers);
        assert_eq!(served.status, status, "`corvid serve` on {path}: {served:?}");
        assert_eq!(built.status, served.status, "{path}: corvid serve gave {served:?}, the built server {built:?}");
        assert!(same_body(&served, &built), "{path}: corvid serve gave {served:?}, the built server {built:?}");
    }
    let pinned = send_as(&built_addr, "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);
    assert_eq!(pinned.body, "\"ana pinned it\"", "the action runs as the grant's person: {pinned:?}");

    // A grant that needs the person's confirmation is asked for through
    // `/mcp`, on both servers alike.
    let served = send_as(&served_addr, "POST", "/actions/tag_card", r#"{"card":7}"#, &assistant);
    let built = send_as(&built_addr, "POST", "/actions/tag_card", r#"{"card":7}"#, &assistant);
    assert_eq!((served.status, serde_json::from_str::<serde_json::Value>(&served.body).unwrap()["error"].as_str().map(str::to_string)), (403, Some("confirmation_required".into())), "{served:?}");
    assert_eq!(built.status, served.status, "corvid serve gave {served:?}, the built server {built:?}");
    assert!(same_body(&served, &built), "corvid serve gave {served:?}, the built server {built:?}");

    // The person reads each call as the assistant's, the same from both.
    let feed = send_as(&built_addr, "GET", "/__activity", "", &ana);
    let feed: serde_json::Value = serde_json::from_str(&feed.body).unwrap();
    let entries = feed["activity"].as_array().expect("a list");
    assert_eq!(entries.len(), 3, "{entries:#?}");
    for entry in entries {
        assert_eq!(entry["requested_by"], serde_json::json!({ "kind": "assistant", "delegation": id, "label": "Desk assistant" }), "{entry:#?}");
        assert_eq!(entry_without_times(entry), entry_without_times(&entries[0]), "{entries:#?}");
    }

    // Revoked, the grant authorizes nothing on either server.
    let revoked = send_as(&served_addr, "DELETE", &format!("/__delegations/{id}"), "", &ana);
    assert_eq!(revoked.status, 204, "{revoked:?}");
    let served = send_as(&served_addr, "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);
    let built = send_as(&built_addr, "POST", "/actions/pin_card", r#"{"card":7}"#, &assistant);
    assert_eq!((served.status, built.status), (401, 401), "corvid serve gave {served:?}, the built server {built:?}");
    assert!(same_body(&served, &built), "corvid serve gave {served:?}, the built server {built:?}");
}

const REFUNDS: &str = r#"identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "tickets.use"
        manager: "approvals.decide"

type CloseRequest:
    reason: String
    amount: Decimal

agent close_as_refunded(ticket: Int, reason: String, by: String) -> String:
    approve CloseAsRefunded(ticket, reason)
    return "Ticket " + ticket.to_string() + " refunded for " + by

@approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action refund(ticket: Int, reason: String, by: Caller) -> String requires authenticated:
    return close_as_refunded(ticket, reason, by.id)

traces: none

server helpdesk:
    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/tickets/{ticket: Int}/refund" body CloseRequest -> json String requires authenticated:
        return close_as_refunded(path.ticket, body.reason, actor.id)
"#;

/// A request to a route behind `@approval` is queued and held by a built
/// server exactly as `corvid serve` queues and holds it: the same `202`,
/// the same queue record, and a held request the other server can run.
#[test]
fn a_built_server_queues_an_approval_and_holds_its_request_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), REFUNDS);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);
    let json = |answer: &Answer| serde_json::from_str::<serde_json::Value>(&answer.body).unwrap_or_else(|_| panic!("JSON, not {}", answer.body));
    let body = r#"{"reason":"charged twice","amount":"12.50"}"#;

    // The same request, queued by each server.
    let queued = |addr: &str, ticket: u32| {
        let answer = send_as(addr, "POST", &format!("/tickets/{ticket}/refund"), body, &hana);
        assert_eq!(answer.status, 202, "{}", answer.body);
        let receipt = json(&answer);
        let id = receipt["approval_id"].as_str().expect("an approval id").to_string();
        assert_eq!(receipt, serde_json::Value::from(corvid_runtime::approval_answers::queued(&id)), "the answer is the one both servers give");
        id
    };
    let by_serve = queued(&served_addr, 7);
    let by_built = queued(&built_addr, 9);

    // A reviewer reads both in one queue, and they differ only in what the
    // requests differ in.
    let read = |id: &str| {
        let answer = send_as(&served_addr, "GET", &format!("/__approvals/{id}"), "", &mo);
        assert_eq!(answer.status, 200, "{}", answer.body);
        let mut record = json(&answer);
        let fields = record.as_object_mut().expect("a record");
        for differs in ["id", "created_ms", "updated_ms"] {
            fields.remove(differs);
        }
        record
    };
    let (from_serve, from_built) = (read(&by_serve), read(&by_built));
    assert_eq!(from_serve["arguments"], serde_json::json!([7, "charged twice"]));
    assert_eq!(from_built["arguments"], serde_json::json!([9, "charged twice"]));
    let without_arguments = |mut record: serde_json::Value| {
        record.as_object_mut().unwrap().remove("arguments");
        record
    };
    assert_eq!(without_arguments(from_serve), without_arguments(from_built), "one record, whichever server queued it");

    // The request the built server held is one `corvid serve` can run: one
    // store and one form. Approved there, it answers as the request would.
    let approved = send_as(&served_addr, "POST", &format!("/__approvals/{by_built}/approve"), "", &mo);
    assert_eq!(approved.status, 200, "{}", approved.body);
    let approved = json(&approved);
    assert_eq!((approved["status"].as_str(), approved["result"].as_str()), (Some("approved"), Some("Ticket 9 refunded for hana")), "{approved}");

    // An action behind `@approval` waits the same way, and its person reads
    // the call as waiting on the approval, whichever server took it.
    let asked = |addr: &str, ticket: u32| {
        let answer = send_as(addr, "POST", "/actions/refund", &format!(r#"{{"ticket":{ticket},"reason":"never arrived"}}"#), &hana);
        assert_eq!(answer.status, 202, "{}", answer.body);
        json(&answer)["approval_id"].as_str().expect("an approval id").to_string()
    };
    let (by_serve, by_built) = (asked(&served_addr, 11), asked(&built_addr, 11));
    let feed = json(&send_as(&served_addr, "GET", "/__activity", "", &hana));
    let waiting = |approval: &str| {
        let entries = feed["activity"].as_array().unwrap_or_else(|| panic!("a feed, not {feed}"));
        let entry = entries.iter().find(|entry| entry["approval"]["id"] == approval).unwrap_or_else(|| panic!("an entry waiting on {approval} in {feed}"));
        let mut entry = entry_without_times(entry);
        entry["approval"].as_object_mut().unwrap().remove("id");
        entry
    };
    assert_eq!(waiting(&by_serve), waiting(&by_built), "one record of a waiting call");
    assert_eq!(waiting(&by_built)["approval"]["status"], "pending");
    // Approved under `corvid serve`, the call the built server recorded ends.
    let approved = json(&send_as(&served_addr, "POST", &format!("/__approvals/{by_built}/approve"), "", &mo));
    assert_eq!((approved["status"].as_str(), approved["result"].as_str()), (Some("approved"), Some("Ticket 11 refunded for hana")), "{approved}");
}

/// What each server answers a reviewer and the requester as one approval
/// is listed, read, refused, approved and denied, with what differs between
/// any two requests (ids and times) taken out.
fn approvals_as_answered(addr: &str, requester: &[(String, String)], reviewer: &[(String, String)]) -> Vec<(String, u16, serde_json::Value)> {
    fn without_ids(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for differs in ["id", "approval_id", "created_ms", "updated_ms", "expires_ms", "result_kept_until_ms"] {
                    fields.remove(differs);
                }
                fields.values_mut().for_each(without_ids);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_ids),
            serde_json::Value::String(text) if text.starts_with("/__approvals/") => *text = "/__approvals/<id>".into(),
            _ => {}
        }
    }
    let mut answers = Vec::new();
    let mut said = |what: &str, answer: Answer| -> serde_json::Value {
        let mut body: serde_json::Value = serde_json::from_str(&answer.body).unwrap_or_else(|_| panic!("{what}: JSON, not {:?}", answer.body));
        let kept = body.clone();
        without_ids(&mut body);
        answers.push((what.to_string(), answer.status, body));
        kept
    };
    let ask = |path: &str, body: &str| send_as(addr, "POST", path, body, requester);
    let refund = r#"{"reason":"charged twice","amount":"12.50"}"#;
    let route = said("a route waits", ask("/tickets/7/refund", refund))["approval_id"].as_str().expect("an id").to_string();
    let action = said("an action waits", ask("/actions/refund", r#"{"ticket":8,"reason":"never arrived"}"#))["approval_id"].as_str().expect("an id").to_string();
    let denied = said("another waits", ask("/tickets/9/refund", refund))["approval_id"].as_str().expect("an id").to_string();

    said("the reviewer lists them", send_as(addr, "GET", "/__approvals", "", reviewer));
    said("nobody signed in lists them", send(addr, "GET", "/__approvals", None, ""));
    said("the requester may not list them", send_as(addr, "GET", "/__approvals", "", requester));
    said("the reviewer reads one", send_as(addr, "GET", &format!("/__approvals/{route}"), "", reviewer));
    said("the requester reads their own", send_as(addr, "GET", &format!("/__approvals/{route}"), "", requester));
    said("an unknown id", send_as(addr, "GET", "/__approvals/apr-none", "", reviewer));
    said("the requester may not approve", send_as(addr, "POST", &format!("/__approvals/{route}/approve"), "", requester));
    said("the reviewer approves the route", send_as(addr, "POST", &format!("/__approvals/{route}/approve"), "", reviewer));
    said("approved twice", send_as(addr, "POST", &format!("/__approvals/{route}/approve"), "", reviewer));
    said("the requester reads what it returned", send_as(addr, "GET", &format!("/__approvals/{route}"), "", requester));
    said("the reviewer approves the action", send_as(addr, "POST", &format!("/__approvals/{action}/approve"), "", reviewer));
    said("the reviewer denies one", send_as(addr, "POST", &format!("/__approvals/{denied}/deny"), "", reviewer));
    said("the reviewer reads the denied one", send_as(addr, "GET", &format!("/__approvals/{denied}"), "", reviewer));
    said("nothing waits", send_as(addr, "GET", "/__approvals", "", reviewer));
    answers
}

/// A built server lists, reads, approves and denies an approval exactly as
/// `corvid serve` does: the same status and body at every step, from the
/// same runtime code, with the held request run by the handler each was
/// built with.
#[test]
fn a_built_server_decides_an_approval_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), REFUNDS);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    let served = approvals_as_answered(&served_addr, &hana, &mo);
    let built = approvals_as_answered(&built_addr, &hana, &mo);
    for (by_serve, by_built) in served.iter().zip(&built) {
        assert_eq!(by_serve, by_built, "corvid serve and the built server answered differently");
    }
    assert_eq!(served.len(), built.len());
    // The run each approval released is the handler's own answer.
    let approved = &built.iter().find(|(what, ..)| what == "the reviewer approves the route").expect("approved").2;
    assert_eq!((approved["status"].as_str(), approved["result"].as_str()), (Some("approved"), Some("Ticket 7 refunded for hana")), "{approved}");
    let approved = &built.iter().find(|(what, ..)| what == "the reviewer approves the action").expect("approved").2;
    assert_eq!(approved["result"].as_str(), Some("Ticket 8 refunded for hana"), "{approved}");

}

/// What a person's browser is shown at each step of deciding from the
/// reviewer's page: the list, one approval as the reviewer and as the
/// requester read it, and the page after each decision made with a form
/// that carries its token in the reserved field. Each page is whole, with
/// the approvals' ids and the times, which differ between runs, written
/// over.
fn approval_pages_as_shown(addr: &str, requester: &[(String, String)], reviewer: &[(String, String)]) -> Vec<(String, u16, String, String)> {
    let refund = r#"{"reason":"charged twice","amount":"12.50"}"#;
    let held = |path: &str| -> String {
        let answer = send_as(addr, "POST", path, refund, requester);
        serde_json::from_str::<serde_json::Value>(&answer.body).unwrap()["approval_id"].as_str().expect("an id").to_string()
    };
    let denied = held("/tickets/7/refund");
    let approved = held("/tickets/9/refund");
    let browser = |headers: &[(String, String)]| {
        let mut headers = headers.to_vec();
        headers.push(("Accept".into(), "text/html".into()));
        headers
    };
    let token = reviewer.iter().find(|(name, _)| name.eq_ignore_ascii_case("x-csrf-token")).map(|(_, value)| value.clone()).expect("a CSRF token");
    // A plain form sets no CSRF header: its token is in the reserved field.
    let form_reviewer: Vec<(String, String)> = browser(reviewer).into_iter().filter(|(name, _)| !name.eq_ignore_ascii_case("x-csrf-token")).collect();
    let with_token = format!("corvid_csrf={token}");
    let mut pages = Vec::new();
    let mut shown = |what: &str, answer: Answer| {
        let mut page = answer.body.replace(&denied, "<denied>").replace(&approved, "<approved>");
        while let Some(at) = page.find("asked by ") {
            let end = page[at..].find("</p>").map_or(page.len(), |end| at + end);
            page.replace_range(at..end, "<when>");
        }
        // Where a browser is sent, when it is sent elsewhere.
        if let Some(location) = &answer.location {
            page = format!("Location: {location}\n{page}");
        }
        pages.push((what.to_string(), answer.status, answer.content_type, page));
    };
    shown("nobody signed in", send_as(addr, "GET", "/__approvals", "", &browser(&[])));
    shown("the reviewer's page", send_as(addr, "GET", "/__approvals", "", &browser(reviewer)));
    shown("the reviewer reads one", send_as(addr, "GET", &format!("/__approvals/{denied}"), "", &browser(reviewer)));
    shown("the requester reads their own", send_as(addr, "GET", &format!("/__approvals/{denied}"), "", &browser(requester)));
    shown("a form without its token", send_typed_as(addr, "POST", &format!("/__approvals/{approved}/approve"), "application/x-www-form-urlencoded", "", &form_reviewer));
    shown("the reviewer denies from the page", send_typed_as(addr, "POST", &format!("/__approvals/{denied}/deny"), "application/x-www-form-urlencoded", &with_token, &form_reviewer));
    shown("denied twice", send_typed_as(addr, "POST", &format!("/__approvals/{denied}/deny"), "application/x-www-form-urlencoded", &with_token, &form_reviewer));
    shown("the reviewer approves from the page", send_typed_as(addr, "POST", &format!("/__approvals/{approved}/approve"), "application/x-www-form-urlencoded", &with_token, &form_reviewer));
    shown("nothing waits", send_as(addr, "GET", "/__approvals", "", &browser(reviewer)));
    pages
}

/// A built server shows a person's browser the reviewer's pages that
/// `corvid serve` shows, whole, and a reviewer decides from them.
#[test]
fn a_built_server_shows_the_approval_pages_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), REFUNDS);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    let served = approval_pages_as_shown(&served_addr, &hana, &mo);
    let built = approval_pages_as_shown(&built_addr, &hana, &mo);
    for (by_serve, by_built) in served.iter().zip(&built) {
        assert_eq!(by_serve, by_built, "corvid serve and the built server showed different pages");
    }
    assert_eq!(served.len(), built.len());
    // What the pages say, so a change to both servers is still seen.
    let page = |what: &str| served.iter().find(|(said, ..)| said == what).unwrap_or_else(|| panic!("{what}"));
    // A browser with nobody signed in is sent to sign in, and back here.
    assert_eq!(page("nobody signed in").1, 303, "{:?}", page("nobody signed in"));
    assert!(page("nobody signed in").3.starts_with("Location: /auth/google/login?next=%2F__approvals\n"), "{:?}", page("nobody signed in"));
    assert!(page("the reviewer's page").3.contains("action=\"/__approvals/<denied>/deny\"") && page("the reviewer's page").3.starts_with("<!doctype html><html lang=\"en\">"), "{:?}", page("the reviewer's page"));
    assert_eq!(page("a form without its token").1, 403, "{:?}", page("a form without its token"));
    assert!(page("a form without its token").3.contains("This was not decided"), "{:?}", page("a form without its token"));
    assert!(page("the reviewer denies from the page").3.contains("<h1>Denied</h1>"), "{:?}", page("the reviewer denies from the page"));
    assert_eq!(page("denied twice").1, 409, "{:?}", page("denied twice"));
    assert!(page("the reviewer approves from the page").3.contains("<h1>Approved</h1>") && page("the reviewer approves from the page").3.contains("Ticket 9 refunded for hana"), "{:?}", page("the reviewer approves from the page"));
    assert!(page("nothing waits").3.contains("Nothing is waiting for approval."), "{:?}", page("nothing waits"));
    assert!(page("the reviewer's page").2.starts_with("text/html"), "{:?}", page("the reviewer's page"));
}

const REFUND_FORM: &str = r#"identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "tickets.use"
        manager: "approvals.decide"

type RefundRequest:
    ticket: Int
    reason: String

agent close_as_refunded(ticket: Int, reason: String, by: String) -> String:
    approve CloseAsRefunded(ticket, reason)
    return "Ticket " + ticket.to_string() + " refunded for " + by

traces: none

server helpdesk:
    route GET "/" -> html:
        return form_for("POST /refunds", "Ask for a refund")

    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refunds" form RefundRequest -> json String requires authenticated:
        return close_as_refunded(body.ticket, body.reason, actor.id)
"#;

/// A browser's form posted to a route behind `@approval` was shown the
/// `202` receipt as raw JSON (market readiness, item 252). It is shown the
/// page an action's form is shown: **Sent for approval**, the form named
/// as its button names it, and **See where it stands** leading to the
/// approval. Both servers answer alike; a program keeps the receipt.
#[test]
fn a_routes_form_sent_for_approval_is_shown_a_page_by_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = write_program(dir.path(), REFUND_FORM);
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let ((_served, served_addr), (_built, built_addr)) = both_servers(dir.path(), &source, &data);

    const FORM: &str = "application/x-www-form-urlencoded";
    let browser = [
        &[("Accept".to_string(), "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8".to_string()), ("Referer".to_string(), "http://localhost/".to_string())][..],
        &hana[..],
    ]
    .concat();
    let script = [&[("Accept".to_string(), "*/*".to_string())][..], &hana[..]].concat();
    // The answer with the approval's address, which differs between any
    // two requests, written over; and that address.
    let waited = |addr: &str, form: &str, headers: &[(String, String)]| -> (Answer, String) {
        let mut answer = send_typed_as(addr, "POST", "/refunds", FORM, form, headers);
        let poll = answer.location.clone().unwrap_or_else(|| panic!("{addr} {form}: an address to read it at: {answer:?}"));
        assert!(poll.starts_with("/__approvals/"), "{answer:?}");
        answer.body = answer.body.replace(&poll, "/__approvals/<id>");
        answer.location = Some("/__approvals/<id>".into());
        (answer, poll)
    };

    for (form, name) in [("corvid_form=1&ticket=7&reason=charged+twice", "Ask for a refund"), ("ticket=8&reason=never+arrived", "Refund request")] {
        let (served, poll) = waited(&served_addr, form, &browser);
        let (built, _) = waited(&built_addr, form, &browser);
        assert_eq!(served.status, 202, "{served:?}");
        assert!(served.content_type.starts_with("text/html"), "a page, not JSON: {served:?}");
        assert!(served.body.contains("<h1>Sent for approval</h1>"), "{served:?}");
        assert!(served.body.contains(&format!("{name} is waiting for someone to approve it.")), "{served:?}");
        assert!(served.body.contains("<a href=\"/__approvals/<id>\">See where it stands</a>") && served.body.contains("<a href=\"/\">Back</a>"), "{served:?}");
        assert!(!served.body.contains("approval_id") && !served.body.contains("Open approvals"), "{served:?}");
        assert_eq!(built, served, "{form}: corvid serve and the built server answered differently");
        // The link leads to a page that says where the request stands.
        let stands = send_as(&served_addr, "GET", &poll, "", &browser);
        assert_eq!(stands.status, 200, "{stands:?}");
        assert!(stands.body.contains("<h1>Waiting for approval</h1>"), "{stands:?}");
    }

    // A program, whether it posts the form or JSON, keeps the receipt.
    for addr in [&served_addr, &built_addr] {
        let answer = send_typed_as(addr, "POST", "/refunds", FORM, "ticket=9&reason=late", &script);
        assert_eq!(answer.status, 202, "{answer:?}");
        let receipt: serde_json::Value = serde_json::from_str(&answer.body).unwrap_or_else(|_| panic!("JSON, not {answer:?}"));
        let id = receipt["approval_id"].as_str().expect("an approval id");
        assert_eq!(receipt, corvid_runtime::approval_answers::queued(id), "{addr}");
    }
}
