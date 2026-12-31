//! Asking a field's rule before storing answers the caller alike on
//! `corvid serve` and on a built server
//! (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! One program goes to both servers: a value the rule takes, a value it
//! refuses (the `400` body whole, as JSON and as a posted form drawn
//! again), a list of refusals, and a breach nobody asked about (`500`).
//! The answers are compared whole.
//!
//! A posted form refused by a returned `Refused` is drawn again holding
//! what was typed, on both servers, as a form refused on its own input is.

mod serve_support;

use serde_json::json;
use std::path::Path;
use std::process::{Child, Command};

const PEOPLE: &str = r#"traces: none

database people:
    engine: sqlite
    location: "people.sqlite"

table Person:
    key id: Int numbered
    name: String where len_between(2, 60)
    points: Int where between(1, 9)

calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"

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

action order(sku: String) -> Result<String, Refused> requires anyone:
    return Order.sku.check(sku.trim())

type NewOrder:
    sku: String shown as "Stock code" where not_blank
    @json(key: "cf-turnstile-response")
    answer: String shown as "Are you a person?" where not_blank

type Answered:
    answer: String where len_between(4, 40)

action order_as_a_person(new: NewOrder) -> Result<String, Refused> requires anyone:
    Answered.answer.check(new.answer)?
    return Order.sku.check(new.sku.trim())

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

fn corvid(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The program in a folder of its own, its table made.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PEOPLE).unwrap();
    for step in [&["migrate", "plan", "main.cor"][..], &["migrate", "up", "--database", "people.sqlite"][..]] {
        let (done, said) = corvid(dir.path(), step);
        assert!(done, "corvid {}: {said}", step.join(" "));
    }
    dir
}

/// A server, its port, and the folder it runs in, removed only once the
/// server is stopped.
struct Running(Child, u16, #[allow(dead_code)] tempfile::TempDir);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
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

/// What one call is answered: its status, and its JSON or its page.
fn ask(port: u16, action: &str, content_type: &str, body: &str, browser: bool) -> (u16, serde_json::Value) {
    let headers = if browser {
        vec![("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/".to_string())]
    } else {
        Vec::new()
    };
    let (status, _, value) = serve_support::request_as(port, "POST", &format!("/actions/{action}"), content_type, body, &headers).expect("the server answers");
    (status, value)
}

/// Each call, whether a browser's form sent it, and the status it is
/// answered with.
fn calls() -> Vec<(&'static str, &'static str, String, bool, u16)> {
    vec![
        // The rule takes the tidied value: stored.
        ("add_person", JSON, json!({"name": " ada "}).to_string(), false, 200),
        // The input passes its own rule, and tidied it breaks the column's.
        ("add_person", JSON, json!({"name": " a "}).to_string(), false, 400),
        ("add_person", FORM, "name=+a+".into(), false, 400),
        // A browser's form is drawn again, the sentence beside the field.
        ("add_person", FORM, "name=+a+".into(), true, 400),
        // Several fields refused in one answer, and one alone.
        ("add_scored", JSON, json!({"name": " a ", "points": 30}).to_string(), false, 400),
        ("add_scored", JSON, json!({"name": " a ", "points": 3}).to_string(), false, 400),
        ("add_scored", JSON, json!({"name": "ada", "points": 30}).to_string(), false, 200),
        // A rule of the program's own, with its author's words.
        ("order", JSON, json!({"sku": "sku 1"}).to_string(), false, 400),
        ("order", JSON, json!({"sku": " SKU-123456 "}).to_string(), false, 200),
        // The rule asked is another type's: the entry names the field the
        // person filled in, by its label and its JSON key.
        ("order_as_a_person", JSON, json!({"sku": "sku 1", "cf-turnstile-response": "a token"}).to_string(), false, 400),
        ("order_as_a_person", FORM, "sku=sku+1&cf-turnstile-response=a+token".into(), true, 400),
        ("order_as_a_person", JSON, json!({"sku": "SKU-123456", "cf-turnstile-response": "abc"}).to_string(), false, 400),
        ("order_as_a_person", FORM, "sku=SKU-123456&cf-turnstile-response=abc".into(), true, 400),
        // Nobody asked: the program's fault, and nothing stored.
        ("add_unchecked", JSON, json!({"name": " a "}).to_string(), false, 500),
        // One row was stored, by the first call.
        ("count_people", JSON, "{}".into(), false, 200),
    ]
}

/// What the comparison below holds a built server to: `corvid serve`
/// answers each call with the status listed, and stores one row.
#[test]
fn corvid_serve_answers_each_call_with_its_status() {
    let served = served();
    for (action, content_type, body, browser, status) in &calls() {
        let answer = ask(served.1, action, content_type, body, *browser);
        assert_eq!(answer.0, *status, "{action} {body}: {}", answer.1);
    }
    assert_eq!(ask(served.1, "count_people", JSON, "{}", false).1, json!(1));
}

#[test]
fn a_rule_asked_before_storing_answers_alike_on_both_servers() {
    let (served, built) = (served(), built());
    for (action, content_type, body, browser, status) in &calls() {
        let from_serve = ask(served.1, action, content_type, body, *browser);
        let from_built = ask(built.1, action, content_type, body, *browser);
        assert_eq!(from_serve.0, *status, "`corvid serve` on {action} {body}: {}", from_serve.1);
        assert_eq!(from_built, from_serve, "the built server answers {action} {body} as `corvid serve` does");
    }
    assert_eq!(ask(built.1, "count_people", JSON, "{}", false).1, json!(1));
}

/// A value nobody asked about stops the run with `500` on a built server
/// too, and its log names the `check` that would have answered the caller,
/// as `corvid serve`'s log does.
#[test]
fn a_built_server_s_log_names_the_check_for_a_value_nobody_asked_about() {
    use std::io::Read;
    let dir = project();
    let mut command = serve_support::built_server(dir.path());
    command.stderr(std::process::Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let mut log = child.stderr.take().expect("the server's log");
    let answer = ask(port, "add_unchecked", JSON, &json!({"name": " a "}).to_string(), false);
    let _ = child.kill();
    let _ = child.wait();
    let mut said = String::new();
    let _ = log.read_to_string(&mut said);
    let _ = Running(child, port, dir);
    assert_eq!(answer.0, 500, "{}", answer.1);
    // The built server logs each failure as a JSON line; its `error` is
    // what `corvid serve`'s log line says after the route.
    let failure = said
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|logged| logged["event"] == "corvid.server.failure")
        .unwrap_or_else(|| panic!("no failure was logged:\n{said}"));
    assert_eq!(
        failure["error"],
        "corvid: runtime error: `Person.name`: Write text of 2 to 60 characters (this value is \"A\", which `len_between(2, 60)` refuses); to answer the caller instead, ask the rule first: `Person.name.check(...)`",
        "the log:\n{said}"
    );
}

/// A route that answers `json` and returns a refusal is answered as an
/// action is, its entry saying the field was in the body, alike on both
/// servers.
#[test]
fn a_route_that_returns_a_refusal_answers_alike_on_both_servers() {
    let (served, built) = (served(), built());
    let post = |port: u16, name: &str| {
        let (status, _, body) = serve_support::request(port, "POST", "/names", &json!({ "name": name }).to_string(), &[]).expect("the server answers");
        (status, body)
    };
    for name in [" a ", " ada "] {
        let from_serve = post(served.1, name);
        assert_eq!(post(built.1, name), from_serve, "the built server answers {name:?} as `corvid serve` does");
    }
    assert_eq!(post(served.1, " a ").0, 400);
}

/// A refusal of a rule the program asked says the label the person read on
/// the form, whichever type's rule it was, and the key a client sent.
#[test]
fn a_returned_refusal_names_the_field_the_person_filled_in() {
    let served = served();
    let entry = |sku: &str, answer: &str| {
        let body = json!({ "sku": sku, "cf-turnstile-response": answer }).to_string();
        ask(served.1, "order_as_a_person", JSON, &body, false).1["refused"][0].clone()
    };
    let stock = entry("sku 1", "a token");
    assert_eq!((&stock["path"], &stock["label"]), (&json!("sku"), &json!("Stock code")), "{stock}");
    let person = entry("SKU-123456", "abc");
    assert_eq!((&person["path"], &person["label"]), (&json!("[\"cf-turnstile-response\"]"), &json!("Are you a person?")), "{person}");

    // On the page, the list at the top says the label the control has.
    let page = ask(served.1, "order_as_a_person", FORM, "sku=sku+1&cf-turnstile-response=a+token", true).1.to_string();
    assert!(page.contains("Stock code: Use the format SKU-123456"), "{page}");
}
