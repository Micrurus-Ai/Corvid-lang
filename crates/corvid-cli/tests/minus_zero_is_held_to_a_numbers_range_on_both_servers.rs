//! `-0` in a JSON body is the whole number 0, and a number's range is held
//! on it: `{"n":-0}` for an `Int where between(1, 30)` is refused with the
//! entry `{"n":0}` gets, on a built server as under `corvid serve`. Before,
//! both servers answered `200` with `0` from a route and from an action
//! that takes the record, and `corvid serve` answered `500 handler_failed`
//! when the rule was on an action's own parameter: the rule measured the
//! number through a reading that has no whole number for `-0`.
//!
//! Every way a JSON number can be written goes to both servers, as a
//! route's body, as an action's whole input, as an action's own parameter
//! and as an optional field, and then as a query and as a form. The
//! answers are compared whole: status, content type and the text of the
//! body. A number its range refuses, or that is no whole number, is
//! answered `400` with its field named and the sentence a query of the
//! same number is told; the handler answers only a number inside the
//! range, with that number. A `Decimal` held to a range is sent the same
//! shapes as its text.

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Child;
use std::process::Command;
use std::time::Duration;

const PICKS: &str = r#"traces: none

type Pick:
    n: Int where between(1, 30)

type Perhaps:
    n: Option<Int> where between(1, 30)

type Price:
    amount: Decimal where between(1, 30)

action by_record(pick: Pick) -> Int requires anyone:
    return pick.n

action by_parameter(n: Int where between(1, 30)) -> Int requires anyone:
    return n

action price_by_record(price: Price) -> Decimal requires anyone:
    return price.amount

action price_by_parameter(amount: Decimal where between(1, 30)) -> Decimal requires anyone:
    return amount

server picks:
    route POST "/pick" body Pick -> json Int:
        return body.n

    route POST "/perhaps" body Perhaps -> json Int:
        return body.n.unwrap_or(-7)

    route GET "/pick" query Pick -> json Int:
        return query.n

    route POST "/pick-form" form Pick -> json Int:
        return body.n

    route POST "/price" body Price -> json Decimal:
        return body.amount

    route GET "/price" query Price -> json Decimal:
        return query.amount

    route POST "/price-form" form Price -> json Decimal:
        return body.amount
"#;

const RANGE: &str = "Write a number between 1 and 30.";
const WHOLE: &str = "Write a whole number.";
const NO_POINT: &str = "Write a whole number, with no decimal point.";
/// Whole numbers no `Int` holds. They are told the field's own range, not
/// the range of every `Int`, most of which the field refuses.
const TOO_LARGE: &[&str] = &["12345678901234567890123", "1.0e400"];
const AMOUNT: &str = "Write an amount such as 12.50.";
const AMOUNT_AS_TEXT: &str = "Write an amount as text, such as \"12.50\".";

const JSON: &str = "application/json";
const FORM: &str = "application/x-www-form-urlencoded";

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
    std::fs::write(dir.path().join("main.cor"), PICKS).unwrap();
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

fn ask(port: u16, method: &str, path: &str, sent_as: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {sent_as}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
fn ask_both(served: &Running, built: &Running, method: &str, path: &str, sent_as: &str, body: &str) -> Answer {
    let from_serve = ask(served.1, method, path, sent_as, body);
    let from_build = ask(built.1, method, path, sent_as, body);
    assert_eq!(from_serve, from_build, "{method} {path} {body}");
    from_serve
}

fn json(answer: &Answer) -> serde_json::Value {
    serde_json::from_str(&answer.body).unwrap_or_else(|error| panic!("serde_json reads the answer ({error}): {answer:?}"))
}

/// `text` as a query or a form carries it: a `+` there is a space unless
/// it is written `%2B`.
fn in_a_url(text: &str) -> String {
    text.replace('+', "%2B")
}

/// `answer` is the refusal of the one value at `field`, told `sentence`,
/// and not anything a handler said.
fn refused_at(answer: &Answer, field: &str, sentence: &str, what: &str) {
    assert_eq!(answer.status, 400, "{what}: {answer:?}");
    let read = json(answer);
    assert_ne!(read["error"], "handler_failed", "{what}: {answer:?}");
    let refused = &read["refused"];
    assert_eq!(refused.as_array().map(Vec::len), Some(1), "{what}: {answer:?}");
    assert_eq!(refused[0]["path"], field, "{what}: {answer:?}");
    assert_eq!(refused[0]["message"], sentence, "{what}: {answer:?}");
}

/// Every way a number is written, and what an `Int where between(1, 30)`
/// is told for it: nothing when it is taken.
const WHOLE_NUMBERS: &[(&str, Option<&str>)] = &[
    ("1", None),
    ("5", None),
    ("30", None),
    ("-0", Some(RANGE)),
    ("0", Some(RANGE)),
    ("31", Some(RANGE)),
    ("-0.0", Some(NO_POINT)),
    ("0.0", Some(NO_POINT)),
    ("30.0", Some(NO_POINT)),
    ("31.0", Some(NO_POINT)),
    ("1e0", Some(WHOLE)),
    ("1E+0", Some(WHOLE)),
    ("-0e0", Some(WHOLE)),
    ("2.5", Some(WHOLE)),
    ("12345678901234567890123", Some(RANGE)),
    ("1.0e400", Some(RANGE)),
];

#[test]
fn every_number_shape_is_held_to_an_ints_range_on_both_servers() {
    let (served, built) = (served(), built());
    for (number, told) in WHOLE_NUMBERS {
        let sent = format!("{{\"n\":{number}}}");
        let text = format!("n={}", in_a_url(number));
        let asked = [
            ("POST", "/pick".to_string(), JSON, sent.clone()),
            ("POST", "/actions/by_record".to_string(), JSON, sent.clone()),
            ("POST", "/actions/by_parameter".to_string(), JSON, sent.clone()),
            ("POST", "/perhaps".to_string(), JSON, sent.clone()),
            ("GET", format!("/pick?{text}"), JSON, String::new()),
            ("POST", "/pick-form".to_string(), FORM, text.clone()),
        ];
        for (method, path, sent_as, body) in asked {
            let what = format!("{method} {path} {body}");
            let answer = ask_both(&served, &built, method, &path, sent_as, &body);
            match told {
                // Only a number inside the range reaches the handler,
                // which answers with it.
                None => assert_eq!((answer.status, answer.body.trim()), (200, *number), "{what}: {answer:?}"),
                Some(sentence) => {
                    refused_at(&answer, "n", sentence, &what);
                    let entry = &json(&answer)["refused"][0];
                    if *sentence == RANGE && !TOO_LARGE.contains(number) {
                        assert_eq!(entry["rule"], "between(1, 30)", "{what}: {answer:?}");
                        assert_eq!(entry["found"], *number, "{what}: {answer:?}");
                    }
                }
            }
        }
    }
}

/// The tester's own request: `{"n":-0}` is answered as `{"n":0}` is, but
/// for the number it names.
#[test]
fn minus_zero_is_refused_as_zero_is_on_both_servers() {
    let (served, built) = (served(), built());
    for place in ["/pick", "/actions/by_record", "/actions/by_parameter", "/perhaps"] {
        let zero = ask_both(&served, &built, "POST", place, JSON, "{\"n\":0}");
        let minus_zero = ask_both(&served, &built, "POST", place, JSON, "{\"n\":-0}");
        refused_at(&minus_zero, "n", RANGE, place);
        assert_eq!((minus_zero.status, &minus_zero.content_type), (zero.status, &zero.content_type), "{place}");
        let (mut zero, mut minus_zero) = (json(&zero), json(&minus_zero));
        assert_eq!(minus_zero["refused"][0]["found"], "-0", "{place}: {minus_zero}");
        // The two answers differ only in the number they name.
        for answer in [&mut zero, &mut minus_zero] {
            answer.as_object_mut().unwrap().retain(|key, _| key != "found" && key != "value");
            answer["refused"][0].as_object_mut().unwrap().retain(|key, _| key != "found" && key != "value");
        }
        assert_eq!(minus_zero, zero, "{place}");
    }
}

/// What a `Decimal where between(1, 30)` is told for each text.
const AMOUNTS: &[(&str, Option<&str>)] = &[
    ("1", None),
    ("5", None),
    ("30.0", None),
    ("-0", Some(RANGE)),
    ("0", Some(RANGE)),
    ("-0.0", Some(RANGE)),
    ("0.0", Some(RANGE)),
    ("31", Some(RANGE)),
    ("31.0", Some(RANGE)),
    ("30.000000000000000000001", Some(RANGE)),
    ("12345678901234567890123", Some(RANGE)),
    ("1e0", Some(AMOUNT)),
    ("1.0e400", Some(AMOUNT)),
];

#[test]
fn every_number_shape_is_held_to_a_decimals_range_on_both_servers() {
    let (served, built) = (served(), built());
    for (amount, told) in AMOUNTS {
        let sent = format!("{{\"amount\":\"{amount}\"}}");
        let text = format!("amount={amount}");
        let asked = [
            ("POST", "/price".to_string(), JSON, sent.clone()),
            ("POST", "/actions/price_by_record".to_string(), JSON, sent.clone()),
            ("POST", "/actions/price_by_parameter".to_string(), JSON, sent.clone()),
            ("GET", format!("/price?{text}"), JSON, String::new()),
            ("POST", "/price-form".to_string(), FORM, text.clone()),
        ];
        for (method, path, sent_as, body) in asked {
            let what = format!("{method} {path} {body}");
            let answer = ask_both(&served, &built, method, &path, sent_as, &body);
            match told {
                None => assert_eq!((answer.status, answer.body.trim().trim_matches('"')), (200, *amount), "{what}: {answer:?}"),
                Some(sentence) => refused_at(&answer, "amount", sentence, &what),
            }
        }
        // The same digits sent as a JSON number are no amount: an amount
        // is sent as its text, so no digit is lost.
        let as_a_number = format!("{{\"amount\":{amount}}}");
        for place in ["/price", "/actions/price_by_record", "/actions/price_by_parameter"] {
            let answer = ask_both(&served, &built, "POST", place, JSON, &as_a_number);
            refused_at(&answer, "amount", AMOUNT_AS_TEXT, &format!("POST {place} {as_a_number}"));
        }
    }
}

/// `corvid act --json` holds the range on `-0` too, and does not run the
/// action.
#[test]
fn corvid_act_holds_a_range_on_minus_zero() {
    let dir = project();
    let act = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["act", "--file", "main.cor"]).args(args).current_dir(dir.path()).output().expect("corvid act runs");
        (output.status.code(), String::from_utf8_lossy(&output.stdout).to_string(), String::from_utf8_lossy(&output.stderr).to_string())
    };
    for action in ["by_record", "by_parameter"] {
        let (code, stdout, stderr) = act(&["--json", "{\"n\":-0}", action]);
        assert_eq!(code, Some(1), "{action}: {stdout} {stderr}");
        assert!(stderr.contains(RANGE), "{action}: {stderr}");
        let (code, stdout, stderr) = act(&["--json", "{\"n\":5}", action]);
        assert_eq!((code, stdout.trim()), (Some(0), "5"), "{action}: {stderr}");
    }
}
