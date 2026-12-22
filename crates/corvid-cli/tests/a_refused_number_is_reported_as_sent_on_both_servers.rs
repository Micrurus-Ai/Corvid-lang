//! A number sent for an `Int` and refused is reported as it was sent, on a
//! built server as under `corvid serve`. Before, the body was read into a
//! 64-bit float before the refusal described it, so `1e-500` was refused
//! as "0.0, a whole number written with a decimal point",
//! `1.00000000000000001` as "1.0, ..." with the advice to drop a decimal
//! point it needed, and `18446744073709551617` as
//! "the out-of-range integer 1.8446744073709552e+19", each with that
//! other number as the entry's `value`.
//!
//! The same bodies go to both servers, as a route's body, as an action's
//! parameter and as an action's whole input, and the answers are compared
//! whole: status, content type and the text of the body. Then the entry's
//! `value` is held to the very text that was sent, and `found` to words
//! that say what that number is.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::time::Duration;

const SHOP: &str = r#"traces: none

type Order:
    quantity: Int

action count_it(quantity: Int) -> Int requires anyone:
    return quantity

action order_it(order: Order) -> Int requires anyone:
    return order.quantity

server shop:
    route POST "/" body Order -> json Order:
        return body
"#;

/// A server, its port, and the folder it runs in, removed only once the
/// server is stopped.
struct Running(Child, u16, #[allow(dead_code)] tempfile::TempDir);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), SHOP).unwrap();
    dir
}

fn served() -> Running {
    let dir = project();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port, dir)
}

fn built() -> Running {
    let dir = project();
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_support::built_server(dir.path()));
    Running(child, port, dir)
}

/// One answer as it came: its status, its content type and the text of
/// its body, never read through a JSON parser, which would change the
/// very numbers this test is about.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

fn post(port: u16, path: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("an answer");
    let (top, rest) = raw.split_once("\r\n\r\n").expect("a head and a body");
    let mut lines = top.lines();
    let status = lines.next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("a status");
    let content_type = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_default();
    Answer { status, content_type, body: rest.to_string() }
}

/// The text of the first refused entry's `value`, exactly as the answer
/// writes it.
fn value_text(body: &str) -> &str {
    let start = body.find("\"value\":").unwrap_or_else(|| panic!("a `value` in {body}")) + "\"value\":".len();
    let rest = &body[start..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    &rest[..end]
}

/// What the first refused entry says it found.
fn found(body: &str) -> String {
    let answer: serde_json::Value = serde_json::from_str(body).unwrap_or_else(|_| panic!("JSON: {body}"));
    answer["refused"][0]["found"].as_str().unwrap_or_else(|| panic!("a `found` in {body}")).to_string()
}

/// Each number refused for an `Int`, and what it is to be called.
const REFUSED: &[(&str, &str)] = &[
    ("1e-500", "the fractional number 1e-500"),
    ("1.00000000000000001", "the fractional number 1.00000000000000001"),
    ("18446744073709551617", "the out-of-range integer 18446744073709551617"),
    ("9999999999999999999999999999999999999", "the out-of-range integer 9999999999999999999999999999999999999"),
    ("9223372036854775808", "the out-of-range integer 9223372036854775808"),
    ("1.5", "the fractional number 1.5"),
    ("2.0", "2.0, a whole number written with a decimal point"),
    ("2.000", "2.000, a whole number written with a decimal point"),
    ("-0.0", "-0.0, a whole number written with a decimal point"),
    ("1e2", "1e2, a whole number written with an exponent"),
];

/// Each number an `Int` takes.
const TAKEN: &[&str] = &["2", "9223372036854775807", "-9223372036854775808"];

#[test]
fn a_refused_number_is_reported_as_sent_on_both_servers() {
    let (served, built) = (served(), built());
    // A route's body, an action's parameter, and an action's whole input.
    for path in ["/", "/actions/count_it", "/actions/order_it"] {
        for (number, words) in REFUSED {
            let body = format!("{{\"quantity\":{number}}}");
            let from_serve = post(served.1, path, &body);
            let from_build = post(built.1, path, &body);
            assert_eq!(from_serve, from_build, "POST {path} {body}");
            assert_eq!(from_serve.status, 400, "POST {path} {body}: {from_serve:?}");
            assert_eq!(value_text(&from_serve.body), *number, "POST {path} {body}: the value is the number sent: {}", from_serve.body);
            assert_eq!(found(&from_serve.body), *words, "POST {path} {body}");
        }
        for number in TAKEN {
            let body = format!("{{\"quantity\":{number}}}");
            let from_serve = post(served.1, path, &body);
            let from_build = post(built.1, path, &body);
            assert_eq!(from_serve, from_build, "POST {path} {body}");
            assert_eq!(from_serve.status, 200, "POST {path} {body}: {from_serve:?}");
            assert!(from_serve.body.contains(number), "POST {path} {body}: {}", from_serve.body);
        }
    }
}
