//! Every refused entry names its field as the form does, in `label`, on a
//! built server as under `corvid serve`: the field's `shown as`, or the
//! label made from its name. The same requests go to both servers, for a
//! form, a query and a JSON body, with a value of the wrong kind, a value a
//! built-in rule refuses, a value a rule of the program's own refuses, and
//! a field that was not sent, and the answers are compared whole.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

const RSVP: &str = r#"calc is_saturday(day: String) -> Bool:
    return day == "2027-03-13"

type Rsvp:
    seats: Int shown as "How many seats" where between(1, 6)
    day: String shown as "Which Saturday" where is_saturday else "Write the date as 2027-03-13."
    due_date: String

traces: none

server rsvp:
    route POST "/rsvp" form Rsvp -> html:
        return body.due_date

    route POST "/rsvp.json" body Rsvp -> json String:
        return body.due_date

    route GET "/rsvp" query Rsvp -> json String:
        return query.due_date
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
    std::fs::write(dir.path().join("main.cor"), RSVP).unwrap();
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

/// What one request is answered: its status, its JSON, and its headers as
/// both servers are held to them.
fn ask(port: u16, method: &str, path: &str, content_type: &str, body: &str) -> (u16, serde_json::Value, Vec<(String, String)>) {
    let (status, headers, value) = serve_support::request_as(port, method, path, content_type, body, &[]).expect("the server answers");
    (status, value, serve_support::compared_headers(&headers))
}

fn labels(refused: &serde_json::Value) -> Vec<(String, String)> {
    let entries = refused["refused"].as_array().unwrap_or_else(|| panic!("a refused list: {refused}"));
    entries.iter().map(|entry| (entry["path"].as_str().unwrap().to_string(), entry["label"].as_str().unwrap_or("no label").to_string())).collect()
}

#[test]
fn a_refused_entry_names_its_field_alike_on_both_servers() {
    let (served, built) = (served(), built());
    const FORM: &str = "application/x-www-form-urlencoded";
    const JSON: &str = "application/json";
    let requests: Vec<(&str, String, &str, String)> = vec![
        // A form: a built-in rule, a value of the wrong kind with a field
        // not sent, and a rule of the program's own.
        ("POST", "/rsvp".into(), FORM, "seats=9&day=2027-03-13&due_date=x".into()),
        ("POST", "/rsvp".into(), FORM, "seats=two&day=2027-03-13".into()),
        ("POST", "/rsvp".into(), FORM, "seats=2&day=tomorrow&due_date=x".into()),
        // A query.
        ("GET", "/rsvp?seats=9&day=2027-03-13&due_date=x".into(), FORM, String::new()),
        ("GET", "/rsvp?seats=two&day=2027-03-13".into(), FORM, String::new()),
        ("GET", "/rsvp?seats=2&day=tomorrow&due_date=x".into(), FORM, String::new()),
        // A JSON body: the decoder's refusals and the rule's, in one list.
        ("POST", "/rsvp.json".into(), JSON, json!({"seats": 9, "day": "tomorrow", "due_date": 3}).to_string()),
        ("POST", "/rsvp.json".into(), JSON, json!({"seats": 2, "day": "tomorrow", "due_date": "x"}).to_string()),
        ("POST", "/rsvp.json".into(), JSON, json!({"seats": 2, "day": "2027-03-13"}).to_string()),
    ];
    for (method, path, content_type, body) in &requests {
        let from_serve = ask(served.1, method, path, content_type, body);
        let from_build = ask(built.1, method, path, content_type, body);
        assert_eq!(from_serve.0, 400, "{method} {path} {body}: {from_serve:?}");
        assert_eq!(from_serve, from_build, "{method} {path} {body}");
    }

    // What the built server says, field by field.
    let named = |path: &str, label: &str| (path.to_string(), label.to_string());
    let form = |body: &str| ask(built.1, "POST", "/rsvp", FORM, body).1;
    assert_eq!(labels(&form("seats=9&day=2027-03-13&due_date=x")), [named("seats", "How many seats")]);
    assert_eq!(labels(&form("seats=two&day=2027-03-13")), [named("seats", "How many seats"), named("due_date", "Due date")]);
    assert_eq!(labels(&form("seats=2&day=tomorrow&due_date=x")), [named("day", "Which Saturday")]);
    let query = |text: &str| ask(built.1, "GET", &format!("/rsvp?{text}"), FORM, "").1;
    assert_eq!(labels(&query("seats=two&day=2027-03-13")), [named("seats", "How many seats"), named("due_date", "Due date")]);
    assert_eq!(labels(&query("seats=2&day=tomorrow&due_date=x")), [named("day", "Which Saturday")]);
}
