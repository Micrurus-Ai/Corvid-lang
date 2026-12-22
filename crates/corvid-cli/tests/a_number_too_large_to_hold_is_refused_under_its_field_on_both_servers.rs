//! A JSON body's number too large to hold is refused under its field, with
//! the sentence the same number gets in a query, on a built server as under
//! `corvid serve` and by `corvid act --json`. Before, the JSON reader
//! refused the whole body as `invalid_json` ("number out of range") before
//! any field was read: no `refused` list, no `path`, no sentence.
//!
//! The same bodies go to both servers, as a route's body, as an action's
//! parameters and as an action's whole input, and the answers are compared
//! whole: status, content type and the text of the body. Then the entry is
//! held to its field, the number as it was sent, and the sentence a query
//! of that number is told. A body that is not JSON is still `invalid_json`.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::time::Duration;

const LAB: &str = r#"traces: none

type Reading:
    level: Float
    count: Int

action by_parameters(level: Float, count: Int) -> Int requires anyone:
    return count

action by_record(reading: Reading) -> Int requires anyone:
    return reading.count

server lab:
    route POST "/reading" body Reading -> json Int:
        return body.count

    route GET "/reading" query Reading -> json Int:
        return query.count
"#;

const FLOAT_RANGE: &str = "Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.";
const INT_RANGE: &str = "Write a whole number between -9223372036854775808 and 9223372036854775807.";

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
    std::fs::write(dir.path().join("main.cor"), LAB).unwrap();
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
/// its body, never read through a JSON parser before it is compared.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

fn ask(port: u16, method: &str, path: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

/// The same request to both servers: their answers are the same, whole.
fn ask_both(served: &Running, built: &Running, method: &str, path: &str, body: &str) -> Answer {
    let from_serve = ask(served.1, method, path, body);
    let from_build = ask(built.1, method, path, body);
    assert_eq!(from_serve, from_build, "{method} {path} {body}");
    from_serve
}

/// The answer read as JSON, each `value` read as `null`: it is the number
/// as it was sent, too large for this reader to hold, and is held as text
/// by [`value_text`].
fn json(answer: &Answer) -> serde_json::Value {
    let mut body = answer.body.clone();
    let mut from = 0;
    while let Some(at) = body[from..].find("\"value\":") {
        let start = from + at;
        let length = value_text(&body[start..]).len();
        let value = start + "\"value\":".len();
        body.replace_range(value..value + length, "null");
        from = value;
    }
    serde_json::from_str(&body).unwrap_or_else(|_| panic!("JSON: {answer:?}"))
}

/// The text of the first refused entry's `value`, exactly as the answer
/// writes it.
fn value_text(body: &str) -> &str {
    let start = body.find("\"value\":").unwrap_or_else(|| panic!("a `value` in {body}")) + "\"value\":".len();
    let rest = &body[start..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    &rest[..end]
}

/// Numbers too large for a `Float` and for an `Int`.
fn too_large() -> Vec<String> {
    vec!["1e400".to_string(), "-1e400".to_string(), "1e999999".to_string(), format!("1{}", "0".repeat(399))]
}

/// The bodies that put `number` in `field` and an ordinary value in the
/// other: what a route reads, what an action reads as its parameters, and
/// what an action reads as its whole input are the same JSON here.
fn body(field: &str, number: &str) -> String {
    match field {
        "level" => format!("{{\"level\":{number},\"count\":1}}"),
        _ => format!("{{\"level\":1.5,\"count\":{number}}}"),
    }
}

/// A route's body, an action's parameters, and an action's whole input.
const PLACES: &[&str] = &["/reading", "/actions/by_parameters", "/actions/by_record"];

#[test]
fn a_number_too_large_to_hold_is_refused_under_its_field_on_both_servers() {
    let (served, built) = (served(), built());
    for number in too_large() {
        for (field, sentence) in [("level", FLOAT_RANGE), ("count", INT_RANGE)] {
            // What a query of the same number is told.
            let query = match field {
                "level" => format!("/reading?level={number}&count=1"),
                _ => format!("/reading?level=1.5&count={number}"),
            };
            let in_query = ask_both(&served, &built, "GET", &query, "");
            assert_eq!(in_query.status, 400, "GET {query}: {in_query:?}");
            assert_eq!(json(&in_query)["refused"][0]["message"], sentence, "GET {query}: {in_query:?}");
            for place in PLACES {
                let sent = body(field, &number);
                let answer = ask_both(&served, &built, "POST", place, &sent);
                assert_eq!(answer.status, 400, "POST {place} {sent}: {answer:?}");
                assert!(!answer.body.contains("invalid_json"), "POST {place} {sent}: {answer:?}");
                let refused = &json(&answer)["refused"];
                assert_eq!(refused.as_array().map(Vec::len), Some(1), "POST {place} {sent}: {answer:?}");
                assert_eq!(refused[0]["path"], field, "POST {place} {sent}: {answer:?}");
                assert_eq!(refused[0]["message"], json(&in_query)["refused"][0]["message"], "POST {place} {sent}: {answer:?}");
                // The value is the number as it was sent, unless it is
                // longer than an entry shows (200 characters); `found`
                // names it either way.
                if number.len() <= 200 {
                    assert_eq!(value_text(&answer.body), number, "POST {place} {sent}: the value is the number sent");
                } else {
                    assert!(!answer.body.contains("\"value\":"), "POST {place} {sent}: {answer:?}");
                }
                let found = refused[0]["found"].as_str().unwrap_or_default().to_string();
                assert!(found.contains(&number), "POST {place} {sent}: {found}");
            }
        }
    }
    // Both fields too large: each is refused under its own name, where a
    // body's every refusal is listed.
    let sent = "{\"level\":1e400,\"count\":-1e400}";
    let answer = ask_both(&served, &built, "POST", "/reading", sent);
    let refused = json(&answer)["refused"].clone();
    let paths: Vec<_> = refused.as_array().expect("a list").iter().map(|entry| entry["path"].clone()).collect();
    assert_eq!(paths, ["level", "count"], "{answer:?}");
    // A number a `Float` holds still reads, and text that is not JSON is
    // still refused as that, with or without a number too large in it.
    let answer = ask_both(&served, &built, "POST", "/reading", "{\"level\":1.7976931348623157e308,\"count\":7}");
    assert_eq!((answer.status, answer.body.as_str()), (200, "7"), "{answer:?}");
    for not_json in ["{\"level\":1e400,", "{\"level\":1e400 \"count\":1}", "{\"level\":01e400,\"count\":1}", "{\"level\":1e400,\"count\":tru}"] {
        for place in PLACES {
            let answer = ask_both(&served, &built, "POST", place, not_json);
            assert_eq!(answer.status, 400, "POST {place} {not_json}: {answer:?}");
            assert!(answer.body.contains("invalid_json"), "POST {place} {not_json}: {answer:?}");
        }
    }
}

/// `corvid act --json` refuses the field with the same sentence and does
/// not run the action.
#[test]
fn corvid_act_refuses_a_number_too_large_to_hold_under_its_field() {
    let dir = project();
    let act = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["act", "--file", "main.cor"]).args(args).current_dir(dir.path()).output().expect("corvid act runs");
        (output.status.code(), String::from_utf8_lossy(&output.stdout).to_string(), String::from_utf8_lossy(&output.stderr).to_string())
    };
    for number in too_large() {
        for (field, sentence) in [("level", FLOAT_RANGE), ("count", INT_RANGE)] {
            for action in ["by_parameters", "by_record"] {
                let sent = body(field, &number);
                let (code, stdout, stderr) = act(&["--json", &sent, action]);
                assert_eq!(code, Some(1), "{action} {sent}: {stdout} {stderr}");
                assert!(stderr.contains(sentence), "{action} {sent}: {stderr}");
                assert!(stderr.contains(field), "{action} {sent}: {stderr}");
                assert!(!stderr.contains("is not JSON"), "{action} {sent}: {stderr}");
            }
        }
    }
    let (code, _, stderr) = act(&["--json", "{\"level\":1e400,", "by_parameters"]);
    assert_ne!(code, Some(0), "{stderr}");
    assert!(stderr.contains("is not JSON"), "{stderr}");
}
