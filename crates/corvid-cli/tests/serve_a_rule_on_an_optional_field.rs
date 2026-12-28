//! A built-in rule on an optional field holds the value when there is one
//! and passes when there is none, wherever it arrives
//! (`docs/proposals/a-rule-on-an-optional-field.md`): a JSON body with the
//! field left out, `null`, kept and broken; a form with it left empty,
//! kept and broken; and an action's own optional parameter. The form's
//! control is drawn without `required` and still carries the rule, and
//! the form brought back after a refusal says the rule's sentence.
//!
//! Each test sends the same requests to `corvid serve`, which runs the
//! program on the interpreter, and to the server `corvid build
//! --target=server` builds as native code, and holds both to the same
//! answers.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command};

const CONTACTS: &str = r#"type NewContact:
    name: String where len_between(1, 40)
    note: Option<String> where len_between(1, 10)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    tip: Option<Decimal> where at_most_places(2)

traces: none

fn described(contact: NewContact) -> String:
    note = match contact.note:
        Some(text) -> text
        None -> "none"
    age = match contact.age:
        Some(n) -> n.to_string()
        None -> "none"
    tip = match contact.tip:
        Some(amount) -> amount.to_string()
        None -> "none"
    return contact.name + " note=" + note + " age=" + age + " tip=" + tip

action remind(note: Option<String> where len_between(1, 10)) -> String requires anyone:
    return match note:
        Some(text) -> "remind " + text
        None -> "remind nothing"

server contacts:
    route GET "/" -> html:
        return form_for("POST /contacts", "Add")

    route POST "/contacts" form NewContact -> html:
        return described(body)

    route POST "/contacts.json" body NewContact -> json String:
        return described(body)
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

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    dir
}

/// `source` under `corvid serve`.
fn served(source: &str) -> Served {
    let dir = project(source);
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

/// `source` as a built server.
fn built(source: &str) -> Served {
    let dir = project(source);
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_support::built_server(dir.path()));
    Served { child, port, _dir: dir }
}

/// The program under `corvid serve` and as a built server, each named for
/// the message of a test that fails on it.
fn servers(source: &str) -> [(&'static str, Served); 2] {
    [("corvid serve", served(source)), ("the built server", built(source))]
}

const NOTE_SENTENCE: &str = "Write text of 1 to 10 characters.";

#[test]
fn a_json_body_passes_an_optional_field_left_out_or_null_and_holds_a_value_to_its_rule() {
    for (server, app) in servers(CONTACTS) {
        let post = |body: Value| serve_support::request(app.port, "POST", "/contacts.json", &body.to_string(), &[]).expect("the server answers");
        for (body, answer) in [
            (json!({"name": "Ada"}), "Ada note=none age=none tip=none"),
            (json!({"name": "Ada", "note": null, "age": null, "tip": null}), "Ada note=none age=none tip=none"),
            (json!({"name": "Ada", "note": "call back", "age": 150, "tip": "2.50"}), "Ada note=call back age=150 tip=2.50"),
        ] {
            let (status, _, kept) = post(body.clone());
            assert_eq!((status, kept.as_str()), (200, Some(answer)), "{server}, {body}: {kept}");
        }
        let (status, _, refused) = post(json!({"name": "Ada", "note": ""}));
        assert_eq!(status, 400, "{server}: {refused}");
        assert_eq!(refused["detail"], format!("`note`: {NOTE_SENTENCE}"), "{server}: {refused}");
        assert_eq!(
            refused["refused"],
            json!([{"path": "note", "in": "body", "label": "Note", "rule": "len_between(1, 10)", "message": NOTE_SENTENCE, "found": "\"\"", "value": "", "missing": false}]),
            "{server}: {refused}"
        );
        // Every refused optional field is named at once, the author's own
        // words where the rule has them.
        let (status, _, refused) = post(json!({"name": "Ada", "note": "eleven char", "age": 151, "tip": "1.005"}));
        assert_eq!(status, 400, "{server}: {refused}");
        let said: Vec<(&str, &str)> = refused["refused"]
            .as_array()
            .expect("entries")
            .iter()
            .map(|entry| (entry["path"].as_str().unwrap_or_default(), entry["message"].as_str().unwrap_or_default()))
            .collect();
        assert_eq!(
            said,
            [("note", NOTE_SENTENCE), ("age", "Write an age from 0 to 150"), ("tip", "Write an amount with at most 2 decimal places.")],
            "{server}: {refused}"
        );
    }
}

#[test]
fn a_form_reads_an_optional_field_left_empty_as_none_and_holds_a_value_to_its_rule() {
    for (server, app) in servers(CONTACTS) {
        let form = |body: &str, headers: &[(String, String)]| {
            serve_support::request_as(app.port, "POST", "/contacts", "application/x-www-form-urlencoded", body, headers).expect("the server answers")
        };
        // A browser sends every control, a blank one as empty text: that is
        // no value, as a field left out is.
        for (body, answer) in [
            ("name=Ada&note=&age=&tip=", "Ada note=none age=none tip=none"),
            ("name=Ada", "Ada note=none age=none tip=none"),
            ("name=Ada&note=call+back&age=0&tip=2.5", "Ada note=call back age=0 tip=2.5"),
        ] {
            let (status, _, page) = form(body, &[]);
            assert_eq!((status, serve_support::the_part(&page).as_str()), (200, answer), "{server}, {body}: {page}");
        }
        let (status, _, refused) = form("name=Ada&note=eleven+char&age=&tip=", &[]);
        assert_eq!(status, 400, "{server}: {refused}");
        assert_eq!(
            refused["refused"],
            json!([{"path": "note", "in": "body", "label": "Note", "rule": "len_between(1, 10)", "message": NOTE_SENTENCE, "found": "eleven char", "value": "eleven char", "missing": false}]),
            "{server}: {refused}"
        );
        let (status, _, refused) = form("name=Ada&note=&age=151&tip=", &[]);
        assert_eq!(status, 400, "{server}: {refused}");
        assert_eq!(refused["detail"], "`age`: Write an age from 0 to 150", "{server}: {refused}");
        // A browser is shown the sentence beside the field, on the form
        // brought back holding what was typed, still not `required`.
        let browser = [("Accept".to_string(), "text/html".to_string())];
        let (status, _, page) = form("name=Ada&note=eleven+char&age=&tip=", &browser);
        assert_eq!(status, 400, "{server}: {page}");
        let page = page.as_str().expect("a page");
        assert!(page.contains(&format!(">{NOTE_SENTENCE}</p>")), "{server}: {page}");
        assert!(page.contains(r#"<input minlength="1" pattern="[\s\S]{1,10}" id="#) && page.contains(r#"name="note" value="eleven char""#), "{server}: {page}");
    }
}

/// The form's controls for the optional fields carry their rules and are
/// not `required`: a browser checks `minlength`, `min`, `max` and
/// `pattern` only on a control that holds something, which is exactly a
/// rule on an `Option`. The required field stays `required`.
#[test]
fn the_forms_control_for_an_optional_field_carries_its_rule_and_is_not_required() {
    for (server, app) in servers(CONTACTS) {
        let (status, _, page) = serve_support::request(app.port, "GET", "/", "", &[]).expect("the server answers");
        assert_eq!(status, 200, "{server}: {page}");
        let page = page.as_str().expect("a page");
        for control in [
            r#"<label>Name<input required minlength="1" pattern="[\s\S]{1,40}" data-corvid-refused="Write text of 1 to 40 characters." name="name"></label>"#,
            r#"<label>Note<input minlength="1" pattern="[\s\S]{1,10}" data-corvid-refused="Write text of 1 to 10 characters." name="note"></label>"#,
            r#"<label>Age<input type="number" step="1" min="0" max="150" data-corvid-refused="Write an age from 0 to 150" data-corvid-unreadable="Write a whole number." name="age"></label>"#,
            r#"<label>Tip<input inputmode="decimal" pattern="[+\-]?[0-9]+(\.[0-9]{1,2})?" data-corvid-refused="Write an amount with at most 2 decimal places." data-corvid-unreadable="Write an amount such as 12.50." data-corvid-readable="[+\-]?[0-9]+(\.[0-9]+)?" name="tip"></label>"#,
        ] {
            assert!(page.contains(control), "{server}: {control} in {page}");
        }
    }
}

/// An action's own optional parameter: left out, `null`, kept and broken.
#[test]
fn an_actions_own_optional_parameter_is_held_on_both_servers() {
    for (server, app) in servers(CONTACTS) {
        let call = |body: Value| serve_support::request(app.port, "POST", "/actions/remind", &body.to_string(), &[]).expect("the server answers");
        for (body, answer) in [(json!({}), "remind nothing"), (json!({"note": null}), "remind nothing"), (json!({"note": "milk"}), "remind milk")] {
            let (status, _, kept) = call(body.clone());
            assert_eq!(status, 200, "{server}, {body}: {kept}");
            assert!(kept.to_string().contains(answer), "{server}, {body}: {kept}");
        }
        let (status, _, refused) = call(json!({"note": ""}));
        assert_eq!(status, 400, "{server}: {refused}");
        assert_eq!(refused["refused"][0]["rule"], "len_between(1, 10)", "{server}: {refused}");
        assert_eq!(refused["refused"][0]["message"], NOTE_SENTENCE, "{server}: {refused}");
    }
}
