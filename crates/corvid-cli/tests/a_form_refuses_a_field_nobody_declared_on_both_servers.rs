//! A posted form that carries a field the program did not declare is
//! refused by the field's name, as a JSON body with an undeclared key is,
//! on `corvid serve` and on a built server alike
//! (docs/proposals/one-input-says-one-thing.md, readiness 695). Each
//! request goes to both servers and the two answers are compared whole.
//!
//! What a form may carry undeclared is the fields Corvid's own forms add,
//! and no other. A query ignores what it does not know, since links gather
//! parameters, and so does a verified delivery, whose provider adds fields.
//! What was typed into an undeclared field is never said back: it may be a
//! password.

mod serve_support;

use corvid_crypto::{hmac_sha256, Bytes, HmacKey};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const SHELF: &str = r#"import "./club" use NewPick

calc is_a_day(day: String) -> Bool:
    return day.starts_with("2027-")

type NewBook:
    title: String where not_blank
    pages: Int where between(1, 5000)

type Loan:
    who: String where not_blank
    day: String where is_a_day

type Delivery:
    text: String

action add_book(new: NewBook) -> String requires anyone:
    return new.title

action pick(new: NewPick) -> String requires anyone:
    return new.name

action move_book(book: Int, day: String where len_between(10, 10)) -> Int requires anyone:
    return book

action lend(new: Loan) -> String requires anyone:
    return new.who

action close_shelf(shelf: Int) -> Int requires anyone:
    return shelf

action count_books() -> Int requires anyone:
    return 3

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server shelf:
    page language: "en"

    route GET "/" -> html:
        return form_for("POST /books", "Add book") + form_for(add_book, "Add it") + button_for(close_shelf, 7, "Close")

    route POST "/books" form NewBook -> html:
        return body.title

    route POST "/books.json" body NewBook -> json String:
        return body.title

    route GET "/books" query NewBook -> json String:
        return query.title

    route POST "/deliveries" form Delivery verified github(secret: "GITHUB_WEBHOOK_SECRET", replays: accepted) -> json String:
        return body.text
"#;

/// A record declared in another file, whose name each server must give.
const CLUB: &str = "public type NewPick:\n    name: String\n";

const PROVIDER_KEY: &str = "corvid-undeclared-field-test-key";

struct Running {
    child: Child,
    port: u16,
    traces: PathBuf,
    #[allow(dead_code)]
    dir: tempfile::TempDir,
}

impl Running {
    fn start(build: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), SHELF).unwrap();
        std::fs::write(dir.path().join("club.cor"), CLUB).unwrap();
        let traces = dir.path().join("traces");
        let mut command = if build {
            serve_support::built_server(dir.path())
        } else {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
            command
        };
        command.stderr(Stdio::piped()).env("CORVID_TEST_TRACE_DIR", &traces).env("GITHUB_WEBHOOK_SECRET", PROVIDER_KEY);
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running { child, port, traces, dir }
    }

    fn ask(&self, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> (u16, Value) {
        let (status, _, answer) = serve_support::request_as(self.port, method, path, content_type, body, headers).expect("the server answers");
        (status, answer)
    }

    /// Stop the server, and what it wrote on standard error and in its
    /// traces.
    fn stop(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let mut said = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut stderr, &mut said);
        }
        said + &all_text(&self.traces)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn all_text(dir: &Path) -> String {
    let mut text = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&all_text(&path));
        } else {
            text.push_str(&String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()));
        }
    }
    text
}

const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";

/// The entry for a field named `name` that `owner` does not declare.
fn undeclared(owner: &str, name: &str, label: &str) -> Value {
    json!({
        "path": name, "in": "body", "label": label, "message": "This is not a field of what is expected here.",
        "found": "a value", "rule": format!("no field (`{owner}` declares no `{name}`)"), "missing": false,
    })
}

/// The whole answer to one undeclared field and nothing else refused.
fn refusal(error: &str, owner: &str, name: &str, label: &str) -> Value {
    let entry = undeclared(owner, name, label);
    json!({
        "error": error, "detail": format!("`{name}`: This is not a field of what is expected here."),
        "path": name, "rule": entry["rule"], "message": entry["message"], "expected": entry["rule"], "found": "a value",
        "refused": [entry],
    })
}

#[test]
fn a_form_with_a_field_nobody_declared_is_refused_by_name_on_both_servers() {
    let (served, built) = (Running::start(false), Running::start(true));
    let both = |what: &str, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]| {
        let from_serve = served.ask(method, path, content_type, body, headers);
        let from_build = built.ask(method, path, content_type, body, headers);
        assert_eq!(from_serve, from_build, "{what}: corvid serve, then the built server");
        from_serve
    };

    // One field nobody declared, each way a form is sent, and the JSON
    // body it is now answered like: the `error` code is all that differs.
    let one = "title=Dune&pages=500&extra=1";
    assert_eq!(both("a route's form", "POST", "/books", FORM, one, &[]), (400, refusal("invalid_form", "NewBook", "extra", "Extra")));
    assert_eq!(both("an action's one record", "POST", "/actions/add_book", FORM, one, &[]), (400, refusal("invalid_form", "NewBook", "extra", "Extra")));
    assert_eq!(
        both("a JSON body", "POST", "/books.json", JSON, &json!({ "title": "Dune", "pages": 500, "extra": 1 }).to_string(), &[]),
        (400, refusal("invalid_body", "NewBook", "extra", "Extra"))
    );
    assert_eq!(
        both("a record from another file", "POST", "/actions/pick", FORM, "name=Bo&due_date=x", &[]),
        (400, refusal("invalid_form", "NewPick", "due_date", "Due date"))
    );
    assert_eq!(
        both("an action's several parameters", "POST", "/actions/move_book", FORM, "book=1&day=2027-01-01&extra=1", &[]),
        (400, refusal("invalid_form", "move_book", "extra", "Extra"))
    );
    assert_eq!(both("an action that takes no input", "POST", "/actions/count_books", FORM, "extra=1", &[]), (400, refusal("invalid_form", "count_books", "extra", "Extra")));

    // Beside other refused values: the form's own fields first, in their
    // order and whichever kind of rule refused, since they are what a
    // person can put right; then the undeclared ones, by name.
    let paths = |answer: &Value| -> Vec<String> { answer["refused"].as_array().unwrap().iter().map(|entry| entry["path"].as_str().unwrap().to_string()).collect() };
    for (what, path, body, expected) in [
        ("a route's form", "/books", "ttle=Dune&pages=0&button=save", vec!["title", "pages", "button", "ttle"]),
        ("an action's one record", "/actions/add_book", "ttle=Dune&pages=0&button=save", vec!["title", "pages", "button", "ttle"]),
        ("an action's parameters", "/actions/move_book", "book=one&day=today&by=ana", vec!["book", "day", "by"]),
        ("a value a calc rule refuses", "/actions/lend", "who=&day=today&by=ana", vec!["who", "day", "by"]),
        ("a value a calc rule refuses and nothing else", "/actions/lend", "who=Bo&day=today&by=ana", vec!["day", "by"]),
    ] {
        let (status, answer) = both(what, "POST", path, FORM, body, &[]);
        assert_eq!((status, paths(&answer)), (400, expected.iter().map(|path| path.to_string()).collect()), "{what}: {answer}");
        assert_eq!(answer["path"], answer["refused"][0]["path"], "{what}: {answer}");
    }

    // The fields Corvid's own forms add go through, and nothing that only
    // looks like one.
    let own = "title=Dune&pages=500&corvid_csrf=&corvid_form=1&corvid_back=%2F";
    assert_eq!(both("a route's form with its own fields", "POST", "/books", FORM, own, &[]).0, 200);
    assert_eq!(both("an action's form with its own fields", "POST", "/actions/add_book", FORM, own, &[]), (200, json!("Dune")));
    assert_eq!(both("a button's form with its own field", "POST", "/actions/close_shelf", FORM, "corvid_csrf=&shelf=7", &[]), (200, json!(7)));
    assert_eq!(
        both("a name like one", "POST", "/books", FORM, "title=Dune&pages=500&corvid_page=1", &[]),
        (400, refusal("invalid_form", "NewBook", "corvid_page", "Corvid page"))
    );
    // Every field name on a page Corvid drew is one of the program's or
    // one of its own, so what the page sends is accepted.
    let (_, page) = both("the page", "GET", "/", JSON, "", &[]);
    let page = page.as_str().expect("a page");
    let names: Vec<&str> = page.split(" name=\"").skip(1).filter_map(|rest| rest.split('"').next()).filter(|name| *name != "viewport").collect();
    assert_eq!(names, ["corvid_csrf", "corvid_form", "title", "pages", "corvid_csrf", "corvid_form", "title", "pages", "corvid_csrf", "shelf"], "{page}");

    // A link gathers parameters: a query ignores them, on a route that
    // reads a query and on the address a form is posted to.
    assert_eq!(both("a query", "GET", "/books?title=Dune&pages=500&utm_source=mail&fbclid=x", JSON, "", &[]), (200, json!("Dune")));
    assert_eq!(both("a form's address", "POST", "/books?utm_source=mail", FORM, "title=Dune&pages=500", &[]).0, 200);

    // A provider adds fields to what it signs without notice.
    let delivery = "text=hello&team_id=T1&trigger_id=9";
    let signature = format!("sha256={}", hmac_sha256(&Bytes::new(delivery.as_bytes()), HmacKey::Bytes(&Bytes::from_utf8_text(PROVIDER_KEY))).to_hex());
    let signed = [("X-Hub-Signature-256".to_string(), signature), ("X-GitHub-Delivery".to_string(), "d-1".to_string())];
    assert_eq!(both("a verified delivery", "POST", "/deliveries", FORM, delivery, &signed), (200, json!("hello")));
    assert_eq!(both("a verified delivery, changed", "POST", "/deliveries", FORM, "text=hullo", &signed).0, 401);
    assert_eq!(both("a verified delivery of another media type", "POST", "/deliveries", JSON, delivery, &signed).0, 415);

    // A password typed into the wrong form is in no answer, page, log or
    // trace; and the page draws the form again without the field, so
    // sending it again goes through.
    let secret = "title=Dune&pages=500&password=hunter2";
    let browser = [("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/".to_string())];
    for path in ["/books", "/actions/add_book"] {
        let (status, answer) = both("a password, to a program", "POST", path, FORM, secret, &[]);
        assert_eq!((status, &answer), (400, &refusal("invalid_form", "NewBook", "password", "Password")), "{path}");
        let (status, page) = both("a password, from a page", "POST", path, FORM, secret, &browser);
        let page = page.as_str().unwrap_or_else(|| panic!("{path}: a page, not {page}"));
        assert_eq!(status, 400, "{path}: {page}");
        assert!(page.contains("<li>Password: This is not a field of what is expected here.</li>"), "{path}: {page}");
        assert!(page.contains("value=\"Dune\"") && !page.contains("name=\"password\""), "{path}: {page}");
        assert!(!page.contains("hunter2"), "{path}: {page}");
    }
    for (server, said) in [("corvid serve", served.stop()), ("the built server", built.stop())] {
        assert!(said.contains("invalid_form"), "{server}: its traces are read");
        assert!(!said.contains("hunter2"), "{server} recorded what was typed");
    }
}
