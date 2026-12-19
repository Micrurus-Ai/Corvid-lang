//! A built server holds a request's values to the calc rules of their
//! types as `corvid serve` does (`docs/proposals/calc-refinements.md`,
//! "Native code, in detail", step b): a JSON body, a form, a query string
//! and an action's input. One program is served by both, and every
//! request gets the same status and the same body: a value its rule
//! accepts, every value a rule refuses with its place and the author's
//! message, and a rule that does not finish, which is the server's
//! failure.

mod serve_support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SHOP: &str = r#"calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

calc even(n: Int) -> Bool:
    return n % 2 == 0

calc stuck(n: Int) -> Bool:
    i = 0
    while true:
        i = i + 1
    return true

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    pairs: Int where even

type Basket:
    orders: List<Order>

type Shipment:
    | Boxed(sku: String where valid_sku, weight: Int)
    | Loose

type Ticket:
    id: Int where stuck

traces: none

server shop:
    route POST "/order" body Order -> json String:
        return body.sku

    route POST "/basket" body Basket -> json Int:
        return body.orders.length()

    route POST "/ship" body Shipment -> json Int:
        return match body:
            Boxed(_, weight) -> weight
            Loose -> 0

    route POST "/order-form" form Order -> json String:
        return body.sku

    route GET "/find" query Order -> json String:
        return query.sku

    route POST "/ticket" body Ticket -> json Int:
        return body.id

action place(order: Order) -> String requires anyone:
    return order.sku

action label(sku: String, order: Order) -> String requires anyone:
    return sku + "/" + order.sku

action open_ticket(ticket: Ticket) -> Int requires anyone:
    return ticket.id
"#;

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A request's status and body.
#[derive(Debug)]
struct Answer {
    status: u16,
    body: String,
}

fn send(addr: &str, method: &str, path: &str, content_type: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(60))).expect("read timeout");
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).expect("write request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read answer");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("status line");
    Answer { status, body: body.to_string() }
}

fn json_of(answer: &Answer) -> serde_json::Value {
    serde_json::from_str(&answer.body).unwrap_or_else(|_| serde_json::Value::String(answer.body.clone()))
}

fn start_built(dir: &Path) -> (ChildGuard, String) {
    let binary = dir.join("target").join("server").join(if cfg!(windows) { "shop_server.exe" } else { "shop_server" });
    let child = Command::new(&binary).env("CORVID_PORT", "0").current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("start the built server");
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
fn a_built_server_holds_a_requests_values_to_their_rules_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let source = dir.path().join("src").join("shop.cor");
    std::fs::write(&source, SHOP).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("build")
        .arg(&source)
        .arg("--target=server")
        .current_dir(dir.path())
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build");
    assert!(built.status.success(), "server build failed:\n{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    let (_built, built_addr) = start_built(dir.path());
    let (served, port) = serve_support::serve_on_its_own_port(Command::new(env!("CARGO_BIN_EXE_corvid")).arg("serve").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path()));
    let _served = ChildGuard(served);
    let served_addr = format!("127.0.0.1:{port}");

    const JSON: &str = "application/json";
    const FORM: &str = "application/x-www-form-urlencoded";
    let cases: [(&str, &str, &str, &str, u16); 31] = [
        ("POST", "/order", JSON, r#"{"sku":"SKU-123456","pairs":2}"#, 200),
        // Refused with the author's message; then with the rule's name.
        ("POST", "/order", JSON, r#"{"sku":"sku 1","pairs":2}"#, 400),
        ("POST", "/order", JSON, r#"{"sku":"SKU-123456","pairs":3}"#, 400),
        // Every refused value, in the order it was sent.
        ("POST", "/order", JSON, r#"{"sku":"sku 1","pairs":3}"#, 400),
        // A value not of its type beside a value a rule refuses: both are
        // named, in the order they were sent, whichever kind of rule
        // refused each.
        ("POST", "/order", JSON, r#"{"sku":"sku 1","pairs":"two"}"#, 400),
        ("POST", "/order", JSON, r#"{"pairs":"two","sku":"sku 1"}"#, 400),
        ("POST", "/basket", JSON, r#"{"orders":[{"sku":"nope","pairs":2},{"sku":"SKU-123456","pairs":"x"}]}"#, 400),
        ("POST", "/order-form", FORM, "sku=nope&pairs=two", 400),
        ("GET", "/find?sku=nope&pairs=two", JSON, "", 400),
        ("POST", "/actions/place", JSON, r#"{"sku":"nope","pairs":"two"}"#, 400),
        ("POST", "/actions/place", FORM, "sku=nope&pairs=two", 400),
        ("POST", "/actions/label", JSON, r#"{"sku":5,"order":{"sku":"nope","pairs":2}}"#, 400),
        // The value a rule refuses sent first, under a parameter and in a
        // list: the keys outside the `refused` list describe it.
        ("POST", "/actions/label", JSON, r#"{"sku":"x","order":{"sku":"nope","pairs":"two"}}"#, 400),
        ("POST", "/basket", JSON, r#"{"orders":[{"sku":"SKU-123456","pairs":3},{"sku":"SKU-123456","pairs":"x"}]}"#, 400),
        // Inside a list, each at its place.
        ("POST", "/basket", JSON, r#"{"orders":[{"sku":"SKU-123456","pairs":2},{"sku":"nope","pairs":2},{"sku":"SKU-000000","pairs":5}]}"#, 400),
        ("POST", "/basket", JSON, r#"{"orders":[{"sku":"SKU-123456","pairs":2}]}"#, 200),
        // A variant's payload.
        ("POST", "/ship", JSON, r#"{"variant":"Boxed","fields":["SKU-123456",7]}"#, 200),
        ("POST", "/ship", JSON, r#"{"variant":"Boxed","fields":["nope",7]}"#, 400),
        ("POST", "/ship", JSON, r#"{"variant":"Loose"}"#, 200),
        // A form and a query.
        ("POST", "/order-form", FORM, "sku=SKU-123456&pairs=4", 200),
        ("POST", "/order-form", FORM, "sku=nope&pairs=5", 400),
        ("GET", "/find?sku=SKU-123456&pairs=2", JSON, "", 200),
        ("GET", "/find?sku=nope&pairs=2", JSON, "", 400),
        // A rule that does not finish is the server's failure.
        ("POST", "/ticket", JSON, r#"{"id":1}"#, 500),
        // An action's input: the whole input, and under its parameter.
        ("POST", "/actions/place", JSON, r#"{"sku":"SKU-123456","pairs":2}"#, 200),
        ("POST", "/actions/place", JSON, r#"{"sku":"nope","pairs":3}"#, 400),
        ("POST", "/actions/label", JSON, r#"{"sku":"x","order":{"sku":"nope","pairs":2}}"#, 400),
        ("POST", "/actions/label", JSON, r#"{"sku":"x","order":{"sku":"SKU-123456","pairs":2}}"#, 200),
        ("POST", "/actions/place", FORM, "sku=nope&pairs=2", 400),
        ("POST", "/actions/place", FORM, "sku=SKU-123456&pairs=2", 200),
        ("POST", "/actions/open_ticket", JSON, r#"{"id":1}"#, 400),
    ];
    for (method, path, content_type, body, status) in cases {
        let served = send(&served_addr, method, path, content_type, body);
        let built = send(&built_addr, method, path, content_type, body);
        assert_eq!(served.status, status, "`corvid serve` on {method} {path} {body}: {served:?}");
        assert_eq!(built.status, served.status, "{method} {path} {body}: corvid serve gave {served:?}, the built server {built:?}");
        assert_eq!(json_of(&built), json_of(&served), "{method} {path} {body}: corvid serve gave {served:?}, the built server {built:?}");
    }

    // What both answered, read once on the built server: the value a rule
    // refused is named beside the one not of its type.
    let mixed = json_of(&send(&built_addr, "POST", "/order", JSON, r#"{"sku":"sku 1","pairs":"two"}"#));
    let places: Vec<&str> = mixed["refused"].as_array().expect("every refusal").iter().map(|entry| entry["path"].as_str().unwrap()).collect();
    assert_eq!(places, ["sku", "pairs"], "{mixed}");
    let mixed = json_of(&send(&built_addr, "POST", "/actions/label", JSON, r#"{"sku":5,"order":{"sku":"nope","pairs":2}}"#));
    let places: Vec<&str> = mixed["refused"].as_array().expect("every refusal").iter().map(|entry| entry["path"].as_str().unwrap()).collect();
    assert_eq!(places, ["sku", "order.sku"], "{mixed}");

    // The keys outside the list describe its first entry. A rule refused
    // the first value sent in each of these, and the keys used to describe
    // the later value the decoder refused, on both servers alike.
    let rule_first: [(&str, &str, &str, &str, &str); 6] = [
        ("POST", "/order", JSON, r#"{"sku":"nope","pairs":"two"}"#, "sku"),
        ("POST", "/order-form", FORM, "sku=nope&pairs=two", "sku"),
        ("GET", "/find?sku=nope&pairs=two", JSON, "", "sku"),
        ("POST", "/actions/place", JSON, r#"{"sku":"nope","pairs":"two"}"#, "sku"),
        ("POST", "/actions/place", FORM, "sku=nope&pairs=two", "sku"),
        ("POST", "/actions/label", JSON, r#"{"sku":"x","order":{"sku":"nope","pairs":"two"}}"#, "order.sku"),
    ];
    for (method, path, content_type, body, first_path) in rule_first {
        let refused = json_of(&send(&built_addr, method, path, content_type, body));
        assert_eq!(refused["refused"][0]["path"], first_path, "{method} {path} {body}: {refused}");
        assert_eq!(
            (refused["field"].as_str(), refused["rule"].as_str(), refused["message"].as_str()),
            (Some("Order.sku"), Some("valid_sku"), Some("Use the format SKU-123456")),
            "{method} {path} {body}: {refused}"
        );
        assert_eq!(refused["detail"], "`Order.sku`: Use the format SKU-123456 (this value is \"nope\", which `valid_sku` refuses)", "{method} {path} {body}: {refused}");
        for key in ["path", "expected", "found", "parameter"] {
            assert!(refused.get(key).is_none(), "{method} {path} {body}: `{key}` would describe the second entry: {refused}");
        }
    }
    // The decoder's refusal first: its own keys, as before.
    let decoder_first = json_of(&send(&built_addr, "POST", "/actions/label", JSON, r#"{"sku":5,"order":{"sku":"nope","pairs":2}}"#));
    assert_eq!(decoder_first["parameter"], "sku", "{decoder_first}");
    assert!(decoder_first.get("field").is_none(), "{decoder_first}");

    // What both answered, read once on the built server.
    let basket =json_of(&send(&built_addr, "POST", "/basket", JSON, r#"{"orders":[{"sku":"SKU-123456","pairs":2},{"sku":"nope","pairs":2},{"sku":"SKU-000000","pairs":5}]}"#));
    let places: Vec<&str> = basket["refused"].as_array().expect("every refusal").iter().map(|entry| entry["path"].as_str().unwrap()).collect();
    assert_eq!(places, ["orders[1].sku", "orders[2].pairs"], "{basket}");
    assert_eq!(basket["message"], "Use the format SKU-123456", "{basket}");
    let ticket = json_of(&send(&built_addr, "POST", "/ticket", JSON, r#"{"id":1}"#));
    assert_eq!(ticket["error"], "rule_not_checked", "{ticket}");
    assert!(ticket["detail"].as_str().unwrap().contains("`Ticket.id`: the rule `stuck` did not finish for this value"), "{ticket}");
}
