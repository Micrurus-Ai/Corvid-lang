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
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DESK).unwrap();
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
}
