//! A rule written on an action's own parameter refuses a value that breaks
//! it with `400` and the entry a record's field gets, on a built server as
//! under `corvid serve`. The same calls go to both servers, as JSON and as
//! a form, for `between` on an `Int` and a `Decimal`, `len_between` on text
//! and a list, `not_blank`, and an action whose one parameter is of a plain
//! type, and the answers are compared whole. Before, a built server read
//! the parameter without its rule and the check where the call starts
//! stopped it, which the caller was told as `500`.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

const RULED: &str = r#"traces: none

action tip(copies: Int where between(1, 9), note: String) -> String requires anyone:
    return note + " x" + copies.to_string()

action name_it(title: String where len_between(2, 8), tag: String where not_blank) -> String requires anyone:
    return title + "/" + tag

action charge(amount: Decimal where between(0.50, 20.00), note: String) -> String requires anyone:
    return note + " " + amount.to_string()

action archive(card: Int where between(1, 9)) -> Int requires anyone:
    return card

action pick(tags: List<String> where len_between(1, 2), note: String) -> String requires anyone:
    return note + ": " + tags.join(", ")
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
    std::fs::write(dir.path().join("main.cor"), RULED).unwrap();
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

/// What one call is answered: its status and its JSON.
fn ask(port: u16, action: &str, content_type: &str, body: &str) -> (u16, serde_json::Value) {
    let (status, _, value) = serve_support::request_as(port, "POST", &format!("/actions/{action}"), content_type, body, &[]).expect("the server answers");
    (status, value)
}

#[test]
fn a_ruled_parameter_is_refused_alike_on_both_servers() {
    let (served, built) = (served(), built());
    const FORM: &str = "application/x-www-form-urlencoded";
    const JSON: &str = "application/json";
    // Each call, and whether it is inside every rule (`200`) or breaks one
    // (`400`).
    let calls: Vec<(&str, &str, String, u16)> = vec![
        ("tip", JSON, json!({"copies": 9, "note": "x"}).to_string(), 200),
        ("tip", JSON, json!({"copies": 30, "note": "x"}).to_string(), 400),
        ("tip", FORM, "copies=9&note=x".into(), 200),
        ("tip", FORM, "copies=30&note=x".into(), 400),
        ("name_it", JSON, json!({"title": "x", "tag": "  "}).to_string(), 400),
        ("name_it", JSON, json!({"title": "xy", "tag": "a"}).to_string(), 200),
        ("name_it", FORM, "title=x&tag=++".into(), 400),
        ("charge", JSON, json!({"amount": "0.50", "note": "x"}).to_string(), 200),
        ("charge", JSON, json!({"amount": "20.00", "note": "x"}).to_string(), 200),
        ("charge", JSON, json!({"amount": "0.49", "note": "x"}).to_string(), 400),
        ("charge", JSON, json!({"amount": "20.01", "note": "x"}).to_string(), 400),
        ("charge", FORM, "amount=20.00&note=x".into(), 200),
        ("charge", FORM, "amount=0.49&note=x".into(), 400),
        // Text that is no `Decimal` at all is held with the others too.
        ("charge", FORM, "amount=12%2C50&note=x".into(), 400),
        ("charge", FORM, "amount=20.01&note=x".into(), 400),
        ("archive", JSON, json!({"card": 0}).to_string(), 400),
        ("archive", JSON, json!({"card": 1}).to_string(), 200),
        ("archive", FORM, "card=0".into(), 400),
        ("pick", JSON, json!({"tags": ["a", "b", "c"], "note": "x"}).to_string(), 400),
        ("pick", JSON, json!({"tags": ["a", "b"], "note": "x"}).to_string(), 200),
        ("pick", FORM, "tags=a&tags=b&tags=c&note=x".into(), 400),
        ("pick", FORM, "tags=a&note=x".into(), 200),
    ];
    for (action, content_type, body, status) in &calls {
        let from_serve = ask(served.1, action, content_type, body);
        let from_built = ask(built.1, action, content_type, body);
        assert_eq!(from_serve.0, *status, "`corvid serve` on {action} {body}: {}", from_serve.1);
        assert_eq!(from_built, from_serve, "the built server answers {action} {body} as `corvid serve` does");
    }
}
