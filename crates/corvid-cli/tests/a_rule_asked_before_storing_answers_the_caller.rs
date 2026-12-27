//! A value an action computed that breaks a column's rule answers the
//! caller, when the action asks the rule first
//! (`docs/proposals/ask-a-rule-before-storing.md`, readiness item 697).
//!
//! The program is the one three testers wrote: the input passes its own
//! rule, the action tidies it, and the tidied value breaks the column's
//! rule. Asked with `Person.name.check(...)` and returned with `?`, the
//! refusal is answered `400` in the shape a refused input has, a posted
//! form is drawn again with the sentence beside the field, and nothing is
//! stored. Not asked, the same value still stops the request with `500`
//! and stores nothing, and the server's log names the line to write.
//!
//! These run the real `corvid serve`.

mod serve_support;

use serde_json::json;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};

const PEOPLE: &str = r#"traces: none

database people:
    engine: sqlite
    location: "people.sqlite"

table Person:
    key id: Int numbered
    name: String where len_between(2, 60)
    points: Int where between(1, 9)

action add_person(name: String where not_blank) -> Result<Person, Refused> requires anyone:
    tidy = Person.name.check(name.trim().to_upper())?
    return Ok(Person.add(tidy, 1))

action add_unchecked(name: String where not_blank) -> Person requires anyone:
    return Person.add(name.trim().to_upper(), 1)

agent both(named: Refused, points: Int) -> List<Refused>:
    return match Person.points.check(points):
        Ok(_) -> [named]
        Err(scored) -> [named, scored]

action add_scored(name: String, points: Int) -> Result<String, List<Refused>> requires anyone:
    return match Person.name.check(name.trim()):
        Ok(tidy) -> Ok(tidy)
        Err(named) -> Err(both(named, points))

action rename(title: String) -> Result<String, Refused> requires anyone:
    return Person.name.check(title.trim())

action count_people() -> Int requires anyone:
    return Person.all().count()

type NewName:
    name: String

server people_api:
    route POST "/names" body NewName -> json Result<String, Refused>:
        return Person.name.check(body.name.trim())
"#;

const JSON: &str = "application/json";
const FORM: &str = "application/x-www-form-urlencoded";
const SENTENCE: &str = "Write text of 2 to 60 characters.";

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "corvid {}: {}{}", args.join(" "), String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// `corvid serve` on the program, its table made, with what it writes to
/// its log kept for the test to read once it is stopped.
struct Served {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Served {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), PEOPLE).unwrap();
        corvid(dir.path(), &["migrate", "plan", "main.cor"]);
        corvid(dir.path(), &["migrate", "up", "--database", "people.sqlite"]);
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path()).stderr(Stdio::piped());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Self { child, port, _dir: dir }
    }

    fn ask(&self, action: &str, content_type: &str, body: &str) -> (u16, serde_json::Value) {
        let (status, _, value) = serve_support::request_as(self.port, "POST", &format!("/actions/{action}"), content_type, body, &[]).expect("the server answers");
        (status, value)
    }

    /// A browser's form: the page it is answered with.
    fn post_form(&self, action: &str, body: &str) -> (u16, String) {
        let browser = [("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/".to_string())];
        let (status, _, value) = serve_support::request_as(self.port, "POST", &format!("/actions/{action}"), FORM, body, &browser).expect("the server answers");
        (status, value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string()))
    }

    fn people(&self) -> serde_json::Value {
        self.ask("count_people", JSON, "{}").1
    }

    /// Stop the server and return everything it wrote to its log.
    fn stop(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let mut log = String::new();
        if let Some(mut pipe) = self.child.stderr.take() {
            let _ = pipe.read_to_string(&mut log);
        }
        log
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The entry a refused `name` gets, whichever way it was refused.
fn name_entry(found: &str, value: &str) -> serde_json::Value {
    json!({
        "path": "name",
        "in": "body",
        "label": "Name",
        "message": SENTENCE,
        "found": found,
        "rule": "len_between(2, 60)",
        "missing": false,
        "value": value,
    })
}

#[test]
fn a_value_the_action_asked_about_answers_400_and_stores_nothing() {
    let served = Served::start();

    // The input passes its own rule; tidied, it is `"A"`, which the
    // column's rule refuses. The whole answer:
    let (status, body) = served.ask("add_person", JSON, &json!({ "name": " a " }).to_string());
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body,
        json!({
            "error": "invalid_input",
            "detail": "`name`: Write text of 2 to 60 characters.",
            "path": "name",
            "rule": "len_between(2, 60)",
            "message": SENTENCE,
            "refused": [name_entry("\"A\"", "A")],
        })
    );
    assert_eq!(served.people(), json!(0), "nothing was stored");

    // A value the rule takes is stored, and answered as before.
    let (status, body) = served.ask("add_person", JSON, &json!({ "name": " ada " }).to_string());
    assert_eq!(status, 200, "{body}");
    assert_eq!((body["tag"].as_str(), body["ok"]["name"].as_str(), body["ok"]["id"].as_i64()), (Some("ok"), Some("ADA"), Some(1)), "{body}");
    assert_eq!(served.people(), json!(1));

    // The input's own rule still refuses before the action runs, in the
    // same shape.
    let (status, body) = served.ask("add_person", JSON, &json!({ "name": "   " }).to_string());
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["refused"][0]["path"], "name", "{body}");
    assert_eq!(body["refused"][0]["rule"], "not_blank", "{body}");
}

#[test]
fn a_returned_list_refuses_each_field_in_one_answer() {
    let served = Served::start();
    let (status, body) = served.ask("add_scored", JSON, &json!({ "name": " a ", "points": 30 }).to_string());
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body,
        json!({
            "error": "invalid_input",
            "detail": "`name`: Write text of 2 to 60 characters. (1 more value was refused.)",
            "path": "name",
            "rule": "len_between(2, 60)",
            "message": SENTENCE,
            "refused": [
                name_entry("\"a\"", "a"),
                {
                    "path": "points",
                    "in": "body",
                    "label": "Points",
                    "message": "Write a number between 1 and 9.",
                    "found": "30",
                    "rule": "between(1, 9)",
                    "missing": false,
                    "value": 30,
                },
            ],
        })
    );
    let (status, body) = served.ask("add_scored", JSON, &json!({ "name": "ada", "points": 30 }).to_string());
    assert_eq!((status, &body), (200, &json!({ "tag": "ok", "ok": "ada" })));
}

/// A route that answers `json` is answered as an action is. Its entry
/// says the field was in the body, and its code is a refused body's.
#[test]
fn a_route_that_returns_a_refusal_answers_400_too() {
    let served = Served::start();
    let post = |name: &str| {
        let (status, _, body) = serve_support::request(served.port, "POST", "/names", &json!({ "name": name }).to_string(), &[]).expect("the server answers");
        (status, body)
    };
    let (status, body) = post(" a ");
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body,
        json!({
            "error": "invalid_body",
            "detail": "`name`: Write text of 2 to 60 characters.",
            "path": "name",
            "rule": "len_between(2, 60)",
            "message": SENTENCE,
            "refused": [name_entry("\"a\"", "a")],
        })
    );
    assert_eq!(post(" ada "), (200, json!({ "tag": "ok", "ok": "ada" })));
}

#[test]
fn a_posted_form_is_drawn_again_with_the_sentence_beside_the_field() {
    let served = Served::start();
    let (status, page) = served.post_form("add_person", "name=+a+");
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("name=\"name\""), "the form again: {page}");
    let under = "<p id=\"corvid-refused-name\" class=\"corvid-refused\">";
    let at = page.find(under).unwrap_or_else(|| panic!("a sentence under `name`: {page}"));
    assert!(page[at..].starts_with(&format!("{under}{SENTENCE}")), "the sentence a refused input gets: {}", &page[at..]);
    assert_eq!(served.people(), json!(0), "nothing was stored");

    // A value the rule takes goes on to the page the form came from.
    let (status, page) = served.post_form("add_person", "name=+ada+");
    assert_eq!(status, 303, "{page}");
    assert_eq!(served.people(), json!(1));
}

/// A refusal that names a field the form does not have is said in the
/// list above the form's fields, by the field's name, and under none of
/// them. The list links to a field only when the form has it.
#[test]
fn a_refusal_of_a_field_the_form_does_not_have_is_said_above_the_form() {
    let served = Served::start();
    let (status, page) = served.post_form("rename", "title=+a+");
    assert_eq!(status, 400, "{page}");
    assert!(page.contains(&format!("<li>Name: {SENTENCE}</li>")), "said in the list, with no link: {page}");
    assert!(!page.contains("corvid-refused-name") && !page.contains("corvid-field-name"), "no field is named `name`, and nothing links to one: {page}");
    assert!(!page.contains("corvid-refused-title"), "`title` was not refused: {page}");
    assert!(page.contains("name=\"title\""), "the form again: {page}");

    // A field the form does have is linked to, as before.
    let (_, page) = served.post_form("add_person", "name=+a+");
    assert!(page.contains(&format!("<li><a href=\"#corvid-field-name\">Name: {SENTENCE}</a></li>")), "{page}");
}

#[test]
fn a_value_nobody_asked_about_still_stops_with_500_and_the_log_names_the_check() {
    let served = Served::start();
    let (status, body) = served.ask("add_unchecked", JSON, &json!({ "name": " a " }).to_string());
    assert_eq!(status, 500, "{body}");
    assert_eq!(body, json!({ "error": "handler_failed", "detail": "the request handler failed; the server log has the details" }));
    assert_eq!(served.people(), json!(0), "nothing was stored");
    let log = served.stop();
    let line = "corvid serve: POST /actions/add_unchecked failed (handler_failed): `Person.name`: Write text of 2 to 60 characters (this value is \"A\", which `len_between(2, 60)` refuses); to answer the caller instead, ask the rule first: `Person.name.check(...)`";
    assert!(log.lines().any(|logged| logged == line), "the log:\n{log}");
}
