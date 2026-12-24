//! A number sent for a `Float` that is not zero but reads as zero is
//! refused, on a built server as under `corvid serve`, in a JSON body, a
//! query, a form and a flag of `corvid act`
//! (docs/proposals/a-float-too-small-to-hold-is-refused.md). Before, a
//! `Float` sent `1e-500` was taken as `0.0`, and the program held a number
//! nobody sent.
//!
//! The same requests go to both servers and the answers are compared
//! whole: status, content type and the text of the body. Then the refusal
//! is held to its sentence, and what is taken to the number the program
//! holds. Zero, however it is written, and a number a `Float` holds only
//! rounded (`1e-320`) are taken.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::time::Duration;

const LAB: &str = r#"traces: none

type Reading:
    level: Float

action record(reading: Reading) -> Float requires anyone:
    return reading.level

type Count:
    n: Int

action tally(count: Count) -> Int requires anyone:
    return count.n

server lab:
    route GET "/count" query Count -> json Int:
        return query.n

    route GET "/counts/{n: Int}" -> json Int:
        return path.n

    route POST "/level" body Reading -> json Float:
        return body.level

    route GET "/level" query Reading -> json Float:
        return query.level

    route GET "/levels/{level: Float}" -> json Float:
        return path.level
"#;

const NEAR_ZERO: &str = "Write 0, or a number no nearer to zero than 5e-324.";
const TOO_LARGE: &str = "Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.";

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
/// its body, never read through a JSON parser, which would change the
/// very numbers this test is about.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

fn ask(port: u16, method: &str, path: &str, content_type: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
fn ask_both(served: &Running, built: &Running, method: &str, path: &str, content_type: &str, body: &str) -> Answer {
    let from_serve = ask(served.1, method, path, content_type, body);
    let from_build = ask(built.1, method, path, content_type, body);
    assert_eq!(from_serve, from_build, "{method} {path} {body}");
    from_serve
}

/// The first refused entry of a refusal, the answer read whole by
/// serde_json, as a generated Rust client reads it.
fn first_refused(answer: &Answer) -> serde_json::Value {
    let body: serde_json::Value = serde_json::from_str(&answer.body).unwrap_or_else(|_| panic!("JSON: {answer:?}"));
    body["refused"][0].clone()
}

/// The text of the first refused entry's `value`, exactly as the answer
/// writes it.
fn value_text(body: &str) -> &str {
    let start = body.find("\"value\":").unwrap_or_else(|| panic!("a `value` in {body}")) + "\"value\":".len();
    let rest = &body[start..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    &rest[..end]
}

/// Each way a value reaches the `Float`: a route's JSON body, an action's
/// JSON input, an action's form, a route's query and a route's path. The
/// request for `number`.
fn requests(number: &str) -> Vec<(&'static str, String, &'static str, String)> {
    const JSON: &str = "application/json";
    const FORM: &str = "application/x-www-form-urlencoded";
    vec![
        ("POST", "/level".to_string(), JSON, format!("{{\"level\":{number}}}")),
        ("POST", "/actions/record".to_string(), JSON, format!("{{\"level\":{number}}}")),
        ("POST", "/actions/record".to_string(), FORM, format!("level={number}")),
        ("GET", format!("/level?level={number}"), FORM, String::new()),
        ("GET", format!("/levels/{number}"), FORM, String::new()),
    ]
}

/// Numbers that are not zero but read as zero.
const NEAR_ZERO_NUMBERS: &[&str] = &["1e-500", "-1e-500", "0.00001e-320", "2e-324"];

/// Numbers a `Float` takes, and the number the program holds, as an
/// answer writes it.
const TAKEN: &[(&str, &str)] = &[
    ("0", "0.0"),
    ("0.0", "0.0"),
    ("-0.0", "-0.0"),
    ("0e5", "0.0"),
    ("0.000", "0.0"),
    ("1e-300", "1e-300"),
    ("1e-320", "1e-320"),
    ("5e-324", "5e-324"),
    ("0.1", "0.1"),
    ("1.5e308", "1.5e+308"),
];

#[test]
fn a_float_too_small_to_hold_is_refused_on_both_servers() {
    let (served, built) = (served(), built());
    for number in NEAR_ZERO_NUMBERS {
        for (method, path, content_type, body) in requests(number) {
            let answer = ask_both(&served, &built, method, &path, content_type, &body);
            assert_eq!(answer.status, 400, "{method} {path} {body}: {answer:?}");
            // A path's refusal says the sentence in `detail`; every other
            // in its `refused` list.
            assert!(answer.body.contains(NEAR_ZERO), "{method} {path} {body}: {answer:?}");
            if content_type == "application/json" {
                let refused = first_refused(&answer);
                assert_eq!(refused["message"], NEAR_ZERO, "{method} {path} {body}: {answer:?}");
                // The value is the number as it was sent, and `found` says it.
                assert_eq!(value_text(&answer.body), *number, "{method} {path} {body}: {}", answer.body);
                assert_eq!(refused["found"], format!("the number {number}, too near zero to hold"), "{method} {path} {body}");
            }
        }
    }
    for (number, held) in TAKEN {
        for (method, path, content_type, body) in requests(number) {
            let answer = ask_both(&served, &built, method, &path, content_type, &body);
            assert_eq!(answer.status, 200, "{method} {path} {body}: {answer:?}");
            assert_eq!(answer.body, *held, "{method} {path} {body}");
        }
    }
    // A leading `+` is a number's sign in request text, as `parse_float`
    // reads it (docs/proposals/text-never-reads-as-nan-or-infinity.md). A
    // form and a query write it `%2B`, since a bare `+` there is a space.
    for (method, path, body) in [
        ("POST", "/actions/record".to_string(), "level=%2B5".to_string()),
        ("GET", "/level?level=%2B5".to_string(), String::new()),
        ("GET", "/levels/+5".to_string(), String::new()),
    ] {
        let answer = ask_both(&served, &built, method, &path, "application/x-www-form-urlencoded", &body);
        assert_eq!((answer.status, answer.body.as_str()), (200, "5.0"), "{method} {path} {body}: {answer:?}");
    }
    // A whole number takes one leading `+` the same way; a second sign is
    // still not a number.
    for (method, path, body) in [
        ("POST", "/actions/tally".to_string(), "n=%2B7".to_string()),
        ("GET", "/count?n=%2B7".to_string(), String::new()),
        ("GET", "/counts/+7".to_string(), String::new()),
    ] {
        let answer = ask_both(&served, &built, method, &path, "application/x-www-form-urlencoded", &body);
        assert_eq!((answer.status, answer.body.as_str()), (200, "7"), "{method} {path} {body}: {answer:?}");
    }
    let answer = ask_both(&served, &built, "GET", "/count?n=%2B%2B7", "application/x-www-form-urlencoded", "");
    assert_eq!(answer.status, 400, "{answer:?}");
    assert!(answer.body.contains("Write a whole number."), "{answer:?}");
    // Too large for a `Float`: told the range however it was sent, a JSON
    // body's number under its field as request text is.
    for (method, path, content_type, body) in requests("1e400") {
        let answer = ask_both(&served, &built, method, &path, content_type, &body);
        assert_eq!(answer.status, 400, "{method} {path} {body}: {answer:?}");
        assert!(answer.body.contains(TOO_LARGE), "{method} {path} {body}: {answer:?}");
        if content_type == "application/json" {
            let refused = first_refused(&answer);
            assert_eq!(refused["message"], TOO_LARGE, "{method} {path} {body}: {answer:?}");
            // No 64-bit float reader reads `1e400` back: `value` is left
            // out, and `found` names it.
            assert!(!answer.body.contains("\"value\":"), "{method} {path} {body}: {}", answer.body);
            assert_eq!(refused["found"], "the number 1e400, too large to hold", "{method} {path} {body}");
        }
    }
}

/// `corvid act`, by its flags and by `--json`, says the same sentence and
/// does not run the action.
#[test]
fn corvid_act_refuses_a_float_too_small_to_hold() {
    let dir = project();
    let act = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["act", "--file", "main.cor"]).args(args).current_dir(dir.path()).output().expect("corvid act runs");
        (output.status.code(), String::from_utf8_lossy(&output.stdout).to_string(), String::from_utf8_lossy(&output.stderr).to_string())
    };
    let (code, _, stderr) = act(&["record", "--level", "1e-500"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(&format!("`--level`: {NEAR_ZERO}")), "{stderr}");
    let (code, _, stderr) = act(&["--json", r#"{"level": -1e-500}"#, "record"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(NEAR_ZERO), "{stderr}");
    let (code, _, stderr) = act(&["record", "--level", "1e400"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(&format!("`--level`: {TOO_LARGE}")), "{stderr}");
    let (code, stdout, stderr) = act(&["record", "--level", "1e-320"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout.trim(), "1e-320", "{stderr}");
    let (code, stdout, stderr) = act(&["record", "--level", "+5"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout.trim(), "5.0", "{stderr}");
    let (code, stdout, stderr) = act(&["tally", "--n", "+7"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout.trim(), "7", "{stderr}");
}
