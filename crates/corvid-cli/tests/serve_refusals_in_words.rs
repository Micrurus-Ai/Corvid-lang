//! A value a range refinement refuses is described in words to whoever
//! sent it: "an empty value is not text of 1 to 80 characters", where it
//! used to quote the source's spelling ("`` is not a value
//! len_between(1, 80)"). A form, a query and a JSON body all say it.
//! Each test starts a real server.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

const DESK: &str = r#"type NewTicket:
    customer: String where len_between(1, 80)
    priority: Int where between(1, 5)

type Search:
    customer: String where len_between(1, 80)
    tags: List<String> where len_between(0, 2)

traces: none

server desk:
    route POST "/tickets" form NewTicket -> html:
        return body.customer

    route POST "/tickets.json" body NewTicket -> json String:
        return body.customer

    route GET "/find" query Search -> json String:
        return query.customer
"#;

struct Served {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve() -> Served {
    serve_program(DESK)
}

fn serve_program(source: &str) -> Served {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

#[test]
fn a_refused_value_is_described_in_words() {
    let app = serve();
    let form = |body: &str, headers: &[(String, String)]| {
        serve_support::request_as(app.port, "POST", "/tickets", "application/x-www-form-urlencoded", body, headers).expect("the server answers")
    };
    let (status, _, page) = form("customer=Ada&priority=2", &[]);
    assert_eq!((status, page.as_str()), (200, Some("Ada")), "{page}");

    // The field a person left empty.
    let (status, _, refused) = form("customer=&priority=2", &[]);
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["detail"], "form param `customer`: an empty value is not text of 1 to 80 characters", "{refused}");

    // A browser is shown the same words, as a sentence beside the field,
    // on the form brought back holding what was typed.
    let browser = [("Accept".to_string(), "text/html".to_string())];
    let (status, _, page) = form("customer=&priority=2", &browser);
    assert_eq!(status, 400, "{page}");
    let page = page.as_str().expect("a page");
    assert!(page.contains("Customer: An empty value is not text of 1 to 80 characters."), "{page}");
    assert!(page.contains(r#"name="priority" value="2""#), "{page}");
    assert!(!page.contains("form param"), "{page}");

    // Every field that is wrong is named at once, not one per try.
    let (status, _, page) = form("customer=&priority=9", &browser);
    assert_eq!(status, 400, "{page}");
    let page = page.as_str().expect("a page");
    assert!(page.contains("<h1>New ticket: two things to fix</h1>"), "{page}");
    assert!(page.contains(r##"href="#corvid-field-priority""##), "{page}");

    let (_, _, refused) = form("customer=Ada&priority=9", &[]);
    assert_eq!(refused["detail"], "form param `priority`: `9` is not a number between 1 and 5", "{refused}");
    // Each entry says which part of the request its value was sent in: a form is a body.
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][0]["in"].as_str()), (Some("priority"), Some("body")), "{refused}");
    // It was sent and refused, so it is not missing; a field left out is.
    assert_eq!(refused["refused"][0]["missing"], false, "{refused}");
    // What was sent comes back as `value`: a form's is the text as typed.
    assert_eq!(refused["refused"][0]["value"], "9", "{refused}");
    let (_, _, refused) = form("priority=2", &[]);
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][0]["missing"].as_bool()), (Some("customer"), Some(true)), "{refused}");
    assert!(refused["refused"][0].get("value").is_none(), "nothing was sent, so there is no value: {refused}");

    let get = |path: &str| serve_support::request(app.port, "GET", path, "", &[]).expect("the server answers");
    let (status, _, refused) = get("/find?customer=Ada&tags=a&tags=b&tags=c");
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["detail"], "query param `tags`: a list of 3 items is not a list of at most 2 items", "{refused}");
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][0]["in"].as_str()), (Some("tags"), Some("query")), "{refused}");
    // A list refused as a whole carries its items.
    assert_eq!(refused["refused"][0]["value"], json!(["a", "b", "c"]), "{refused}");

    // A JSON body names the path, and says the same thing.
    let (status, _, refused) =
        serve_support::request(app.port, "POST", "/tickets.json", &json!({"customer": "", "priority": 2}).to_string(), &[]).expect("the server answers");
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["expected"], "text of 1 to 80 characters", "{refused}");
    assert_eq!(refused["detail"], "at `customer`: expected text of 1 to 80 characters, found \"\"", "{refused}");
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][0]["in"].as_str()), (Some("customer"), Some("body")), "{refused}");
    // A JSON body's value is the JSON itself: text is text, a number a number.
    assert_eq!(refused["refused"][0]["value"], "", "{refused}");
    let (_, _, refused) =
        serve_support::request(app.port, "POST", "/tickets.json", &json!({"customer": "Ada", "priority": 9}).to_string(), &[]).expect("the server answers");
    assert_eq!((refused["refused"][0]["path"].as_str(), &refused["refused"][0]["value"]), (Some("priority"), &json!(9)), "{refused}");
    // A field with no `shown as` is named as a form names it, from its name.
    assert_eq!(refused["refused"][0]["label"], "Priority", "{refused}");
}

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

/// Every entry names its field as the form does, in `label`: the field's
/// `shown as`, or the label made from its name. It is the same for a form,
/// a query and a JSON body, for a value of the wrong kind, a value a
/// built-in rule refuses, a value a rule of the program's own refuses, and
/// a field that was not sent.
#[test]
fn a_refused_entry_names_its_field_as_the_form_does() {
    let app = serve_program(RSVP);
    let labels = |refused: &serde_json::Value| -> Vec<(String, String)> {
        let entries = refused["refused"].as_array().unwrap_or_else(|| panic!("a refused list: {refused}"));
        entries.iter().map(|entry| (entry["path"].as_str().unwrap().to_string(), entry["label"].as_str().unwrap_or("no label").to_string())).collect()
    };
    let named = |path: &str, label: &str| (path.to_string(), label.to_string());
    let form = |body: &str| serve_support::request_as(app.port, "POST", "/rsvp", "application/x-www-form-urlencoded", body, &[]).expect("the server answers").2;
    let query = |text: &str| serve_support::request(app.port, "GET", &format!("/rsvp?{text}"), "", &[]).expect("the server answers").2;
    let body = |sent: serde_json::Value| serve_support::request(app.port, "POST", "/rsvp.json", &sent.to_string(), &[]).expect("the server answers").2;

    // A form: a built-in rule, a value of the wrong kind with a field not
    // sent, and a rule of the program's own.
    assert_eq!(labels(&form("seats=9&day=2027-03-13&due_date=x")), [named("seats", "How many seats")]);
    assert_eq!(labels(&form("seats=two&day=2027-03-13")), [named("seats", "How many seats"), named("due_date", "Due date")]);
    assert_eq!(labels(&form("seats=2&day=tomorrow&due_date=x")), [named("day", "Which Saturday")]);
    // A query says the same.
    assert_eq!(labels(&query("seats=9&day=2027-03-13&due_date=x")), [named("seats", "How many seats")]);
    assert_eq!(labels(&query("seats=2&day=tomorrow&due_date=x")), [named("day", "Which Saturday")]);
    // A JSON body: the decoder's refusals and the rule's, in one list.
    let mixed = labels(&body(json!({"seats": 9, "day": "tomorrow", "due_date": 3})));
    for expected in [named("seats", "How many seats"), named("day", "Which Saturday"), named("due_date", "Due date")] {
        assert!(mixed.contains(&expected), "{expected:?} is not among {mixed:?}");
    }
    assert_eq!(labels(&body(json!({"seats": 2, "day": "tomorrow", "due_date": "x"}))), [named("day", "Which Saturday")]);
}
