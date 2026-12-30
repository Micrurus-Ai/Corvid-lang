//! JSON that gives a key two values says two things, and is refused by the
//! key's name at any depth, on `corvid serve` and on a built server alike
//! (docs/proposals/one-input-says-one-thing.md, readiness 695). Each
//! request goes to both servers and the two answers are compared whole.
//! An assistant's call is held to the same rule in
//! `an_assistant_reaches_the_same_tools_on_both_servers.rs`, and
//! `corvid act --json` in `act_command.rs`.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command, Stdio};

const SHOP: &str = r#"type Line:
    sku: String
    quantity: Int where between(1, 99)

type Order:
    customer: String where not_blank
    lines: List<Line>
    counts: Map<String, Int>
    password: Option<String>

action place(order: Order) -> String requires anyone:
    return order.customer

action rename(card: Int, line: Line) -> String requires anyone:
    return line.sku

action total(amounts: List<Int>) -> Int requires anyone:
    return amounts.length()

traces: none

server shop:
    route POST "/orders" body Order -> json String:
        return body.customer
"#;

/// A server, its port, and the folder it runs in, removed only once the
/// server is stopped.
struct Running(Child, u16, #[allow(dead_code)] tempfile::TempDir);

impl Running {
    fn start(build: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), SHOP).unwrap();
        let mut command = if build {
            serve_support::built_server(dir.path())
        } else {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
            command
        };
        let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::piped()));
        Running(child, port, dir)
    }

    fn ask(&self, path: &str, body: &str) -> (u16, Value) {
        let (status, _, answer) = serve_support::request_as(self.1, "POST", path, "application/json", body, &[]).expect("the server answers");
        (status, answer)
    }

    /// Stop the server, and what it wrote on standard error.
    fn stop(mut self) -> String {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let mut said = String::new();
        if let Some(mut stderr) = self.0.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut stderr, &mut said);
        }
        said
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn json_that_gives_a_key_two_values_is_refused_by_name_on_both_servers() {
    let (served, built) = (Running::start(false), Running::start(true));
    let entry = |path: &str, label: &str, found: &str| {
        json!({
            "path": path, "in": "body", "label": label, "message": "Give one value here.",
            "found": found, "rule": "one value", "missing": false,
        })
    };
    let answer = |error: &str, path: &str, label: &str| {
        json!({
            "error": error, "detail": format!("`{path}`: Give one value here."),
            "path": path, "rule": "one value", "message": "Give one value here.",
            "expected": "one value", "found": "2 values",
            "refused": [entry(path, label, "2 values")],
        })
    };
    let of_a_parameter = |path: &str, label: &str, parameter: &str| {
        let mut answer = answer("invalid_input", path, label);
        answer["parameter"] = json!(parameter);
        answer
    };
    let order = r#"{"customer": "", "customer": "Ana", "lines": [], "counts": {}}"#;
    let line = r#"{"customer": "Ana", "lines": [{"sku": "a", "quantity": 1}, {"sku": "b", "quantity": 1, "quantity": 50}], "counts": {}}"#;
    let map = r#"{"customer": "Ana", "lines": [], "counts": {"a b": 1, "a b": 2}}"#;
    let requests: Vec<(&str, &str, &str, Value)> = vec![
        ("a key at the top of a route's body", "/orders", order, answer("invalid_body", "customer", "Customer")),
        ("a key inside a list's record, to a route", "/orders", line, answer("invalid_body", "lines[1].quantity", "Quantity")),
        ("a map's key, to a route", "/orders", map, answer("invalid_body", r#"counts["a b"]"#, "Counts")),
        ("a key at the top of an action's one record", "/actions/place", order, answer("invalid_body", "customer", "Customer")),
        ("a key inside a list's record, to an action", "/actions/place", line, answer("invalid_body", "lines[1].quantity", "Quantity")),
        ("one of an action's parameters", "/actions/rename", r#"{"card": 1, "card": 2, "line": {"sku": "a", "quantity": 1}}"#, of_a_parameter("card", "Card", "card")),
        ("a key inside a parameter", "/actions/rename", r#"{"card": 1, "line": {"sku": "a", "sku": "b", "quantity": 1}}"#, of_a_parameter("line.sku", "Sku", "line")),
        ("a key nobody declared, in a list where an object goes", "/actions/rename", r#"[{"x": 1, "x": 2}]"#, answer("invalid_input", "[0].x", "X")),
        // Nothing else in the body is read: which of its values a rule
        // would be asked about is what is not known.
        ("beside a value a rule refuses", "/orders", r#"{"customer": "", "lines": [], "counts": {}, "counts": {}}"#, answer("invalid_body", "counts", "Counts")),
    ];
    for (what, path, body, expected) in &requests {
        let from_serve = served.ask(path, body);
        let from_build = built.ask(path, body);
        assert_eq!(from_serve, (400, expected.clone()), "{what}: corvid serve");
        assert_eq!(from_build, (400, expected.clone()), "{what}: the built server");
    }

    // Two keys, and one given three times: each is named, in the order
    // they are met.
    let two = r#"{"customer": "Ana", "customer": "Bo", "customer": "Cy", "lines": [{"sku": "a", "sku": "b", "quantity": 1}], "counts": {}}"#;
    let from_serve = served.ask("/orders", two);
    assert_eq!(from_serve, built.ask("/orders", two));
    assert_eq!(from_serve.1["refused"], json!([entry("lines[0].sku", "Sku", "2 values"), entry("customer", "Customer", "3 values")]));
    assert_eq!(from_serve.1["detail"], "`lines[0].sku`: Give one value here. (1 more value was refused.)");

    // One value under each key is read as it was: the same key in two
    // records, and in a text that holds JSON.
    let once = r#"{"customer": "{\"a\": 1, \"a\": 2}", "lines": [{"sku": "a", "quantity": 1}, {"sku": "a", "quantity": 1}], "counts": {"sku": 1}}"#;
    for path in ["/orders", "/actions/place"] {
        let from_serve = served.ask(path, once);
        assert_eq!(from_serve, (200, json!(r#"{"a": 1, "a": 2}"#)), "{path}");
        assert_eq!(from_serve, built.ask(path, once), "{path}");
    }
    // Text that is not JSON is told so, as before.
    let not_json = r#"{"customer": "Ana", "customer": }"#;
    let from_serve = served.ask("/orders", not_json);
    assert_eq!((from_serve.0, from_serve.1["error"].as_str()), (400, Some("invalid_json")), "{}", from_serve.1);
    assert_eq!(from_serve, built.ask("/orders", not_json));

    // A repeated key's values are in no answer and no log: neither has
    // been read as its type, so one may be a secret.
    let secret = r#"{"customer": "Ana", "lines": [], "counts": {}, "password": "hunter2-first", "password": "hunter2-last"}"#;
    let from_serve = served.ask("/orders", secret);
    assert_eq!(from_serve, (400, answer("invalid_body", "password", "Password")));
    assert_eq!(from_serve, built.ask("/orders", secret));
    for (server, said) in [("corvid serve", served.stop()), ("the built server", built.stop())] {
        assert!(!said.contains("hunter2"), "{server} wrote a refused value to its log: {said}");
    }
}
