//! A live page's form holds an optional field, as a posted form does
//! (readiness item 257). One record with an optional text, number, choice
//! and truth, each with or without a rule, is edited in place by a page
//! that keeps it in browser memory, and posted by a form to a route.
//!
//! The page script is handed each field as a description: its JSON schema,
//! its value, its label and the one sentence that says what to write. An
//! optional field's schema is its inner type's, rule included, that may
//! also be `null`; its empty value is `null`. The posted form reads an
//! empty control as `None`, holds a present value to the rule, and refuses
//! a broken one with the sentence the live page's description carries.
//!
//! Each test runs on `corvid serve`, which runs the program on the
//! interpreter, and on the server `corvid build --target=server` builds as
//! native code, and holds both to the same answers. What the page script
//! does with the description in a browser is held by
//! `scripts/verify_live_page_optional_fields.py`.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command};

const PROFILES: &str = r#"import "std:ui" as ui

choice Shade:
    Light
    Dark

type Profile:
    name: String where len_between(1, 40)
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    shade: Option<Shade>
    pinned: Option<Bool>

traces: none

calc said(profile: Profile) -> String:
    note = match profile.note:
        Some(text) -> text
        None -> "none"
    age = match profile.age:
        Some(n) -> n.to_string()
        None -> "none"
    shade = match profile.shade:
        Some(Light) -> "Light"
        Some(Dark) -> "Dark"
        None -> "none"
    pinned = match profile.pinned:
        Some(flag) -> flag.to_string()
        None -> "none"
    return profile.name + " note=" + note + " age=" + age + " shade=" + shade + " pinned=" + pinned

calc profile_editor(initial: Profile) -> ui.View:
    browser state profile = initial
    controls = ui.stack:
        ui.field("Name", bind profile.name)
        ui.field("Note", bind profile.note)
        ui.field("Age", bind profile.age)
        ui.field("Shade", bind profile.shade)
        ui.field("Pinned", bind profile.pinned)
    return ui.local_selection(profile, controls, ui.record_text("{name}: {note}"))

server profiles:
    route GET "/" -> html:
        editor = profile_editor(Profile("Ada", None, Some(36), None, None))
        return ui.interactive_page("Profile", [ui.assistant_selection(editor, "update_profile", "Update the profile.")])

    route GET "/form" -> html:
        return form_for("POST /profiles", "Save")

    route POST "/profiles" form Profile -> html:
        return said(body)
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

fn served(source: &str) -> Served {
    let dir = project(source);
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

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

/// Every field description the page hands its script, in order, read back
/// from the page's `data-record-field` attributes.
fn described_fields(page: &str) -> Vec<Value> {
    page.split("data-record-field=\"")
        .skip(1)
        .map(|rest| {
            let attribute = rest.split('"').next().unwrap();
            let text = attribute.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("a field description is JSON ({error}): {text}"))
        })
        .collect()
}

#[test]
fn a_live_page_and_a_posted_form_hold_an_optional_field_alike_on_both_servers() {
    let expected = json!([
        {"name": "name", "label": "Name", "schema": {"type": "string", "minLength": 1, "maxLength": 40}, "value": "Ada", "refused": "Write text of 1 to 40 characters."},
        {"name": "note", "label": "Note", "schema": {"type": ["string", "null"], "minLength": 1, "maxLength": 80}, "value": null, "refused": "Write text of 1 to 80 characters."},
        {"name": "age", "label": "Age", "schema": {"type": ["integer", "null"], "minimum": 0, "maximum": 150}, "value": 36, "refused": "Write an age from 0 to 150"},
        {"name": "shade", "label": "Shade", "schema": {"type": ["string", "null"], "enum": ["Light", "Dark", null]}, "value": null, "refused": "Choose one of Light, Dark."},
        {"name": "pinned", "label": "Pinned", "schema": {"type": ["boolean", "null"]}, "value": null, "refused": "Write true or false."},
    ]);
    let mut pages = Vec::new();
    for (server, app) in servers(PROFILES) {
        // The live page: every field described, the optional ones by their
        // inner type's schema that may also be `null`, empty as `null`.
        let (status, _, page) = serve_support::request(app.port, "GET", "/", "", &[]).expect("the server answers");
        assert_eq!(status, 200, "{server}: {page}");
        let page = page.as_str().expect("a page").to_string();
        let fields = described_fields(&page);
        assert_eq!(Value::Array(fields.clone()), expected, "{server}: {page}");
        // Each control keeps the label it is drawn inside.
        for (label, name) in [("Note", "note"), ("Age", "age"), ("Shade", "shade"), ("Pinned", "pinned")] {
            assert!(page.contains(&format!("<label>{label}<span data-local-field=\"{name}\"></span></label>")), "{server}: {label} in {page}");
        }

        // The posted form: an empty control is `None`, a present value is
        // held to its rule, and a broken one is refused with the sentence
        // the live page's description says.
        let form = |body: &str| {
            serve_support::request_as(app.port, "POST", "/profiles", "application/x-www-form-urlencoded", body, &[]).expect("the server answers")
        };
        for (body, answer) in [
            ("name=Ada&note=&age=&shade=&pinned=", "Ada note=none age=none shade=none pinned=none"),
            ("name=Ada&note=call+back&age=150&shade=Dark&pinned=false", "Ada note=call back age=150 shade=Dark pinned=false"),
            ("name=Ada&note=x&age=0&shade=Light&pinned=true", "Ada note=x age=0 shade=Light pinned=true"),
        ] {
            let (status, _, page) = form(body);
            assert_eq!((status, serve_support::the_part(&page).as_str()), (200, answer), "{server}, {body}: {page}");
        }
        let long = "x".repeat(81);
        for (field, body) in [
            ("note", format!("name=Ada&note={long}&age=&shade=&pinned=")),
            ("age", "name=Ada&note=&age=151&shade=&pinned=".to_string()),
            ("age", "name=Ada&note=&age=-1&shade=&pinned=".to_string()),
            ("shade", "name=Ada&note=&age=&shade=Grey&pinned=".to_string()),
            ("pinned", "name=Ada&note=&age=&shade=&pinned=maybe".to_string()),
            ("name", "name=&note=&age=&shade=&pinned=".to_string()),
        ] {
            let (status, _, refused) = form(&body);
            assert_eq!(status, 400, "{server}, {body}: {refused}");
            let entry = &refused["refused"][0];
            assert_eq!(entry["path"], field, "{server}, {body}: {refused}");
            let described = fields.iter().find(|described| described["name"] == field).expect("the field is described");
            assert_eq!(entry["message"], described["refused"], "{server}, {body}: the posted form and the live page say one sentence: {refused}");
            assert_eq!(entry["label"], described["label"], "{server}, {body}: {refused}");
        }
        pages.push(page);
    }
    assert_eq!(pages[0], pages[1], "the built server draws the live page `corvid serve` draws");
}
