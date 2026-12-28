//! What a generated form tells the browser about each field's rule is what
//! the server holds the field to, on `corvid serve`, which runs the
//! program on the interpreter, and on the server
//! `corvid build --target=server` builds as native code.
//!
//! - The amount a sentence shows as an example is one the field's own rule
//!   accepts: a `Decimal` held to `at_most_places(1)` is told "such as
//!   12.5", never "12.50", in the form before anything is sent and in the
//!   server's refusal alike (readiness item 867).
//! - A text rule's lengths reach the field's control as a `pattern` that
//!   counts characters as the server does, and never as `maxlength`,
//!   which counts an emoji as two: the most characters the control allows
//!   are accepted by the server and one more is refused, in letters and
//!   in emoji (readiness item 873).
//! - A refused field is marked `aria-invalid` and described by the
//!   sentence under it on the form the server draws again, and both
//!   servers send the one script that marks a field when a refusal is
//!   shown without loading the page again (readiness item 893).
//!
//! What a browser does with the page is held by
//! `scripts/verify_a_generated_form_carries_its_rules.py`, which serves
//! this file's program.

mod serve_support;

use std::process::{Child, Command};

const SHOP: &str = r#"type Order:
    tip: Decimal where at_most_places(1)
    fee: Decimal where between(100, 200)
    units: Decimal where at_most_places(0)
    plain: Decimal
    spare: Option<Decimal> where at_most_places(1)
    name: String where len_between(2, 20)
    code: String where len_between(0, 8)
    title: String where len_between(1, 30) and not_blank
    story: String where len_between(0, 200)
    nick: Option<String> where len_between(2, 5)

action order(order: Order) -> String requires anyone:
    return "ordered for " + order.name

action weigh(grams: Decimal where at_most_places(1), label: String where len_between(2, 20)) -> String requires anyone:
    return "weighed " + label

traces: none

server shop:
    route GET "/form" -> html:
        return form_for("POST /orders", "Order") + form_for(order, "Send")

    route GET "/region" -> html:
        return "<section data-corvid-form-region>" + form_for(order, "Send") + "<p role='status' data-corvid-form-status></p><div data-corvid-form-result></div></section>"

    route POST "/orders" form Order -> html:
        return body.name
"#;

/// A form that holds a value of every field the server accepts.
const GOOD: [(&str, &str); 10] = [
    ("tip", "1.5"),
    ("fee", "150"),
    ("units", "3"),
    ("plain", "9.99"),
    ("spare", ""),
    ("name", "Ada"),
    ("code", "AB"),
    ("title", "Tea"),
    ("story", ""),
    ("nick", ""),
];

const UNREADABLE: &str = "data-corvid-unreadable";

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

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), SHOP).unwrap();
    dir
}

fn served() -> Served {
    let dir = project();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

fn built() -> Served {
    let dir = project();
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_support::built_server(dir.path()));
    Served { child, port, _dir: dir }
}

fn both_servers() -> [(&'static str, Served); 2] {
    [("corvid serve", served()), ("the built server", built())]
}

fn browser() -> Vec<(String, String)> {
    vec![("Accept".to_string(), "text/html,application/xhtml+xml,*/*;q=0.8".to_string()), ("Referer".to_string(), "http://localhost/form".to_string())]
}

/// The opening tag of the first control named `name` in `page`.
fn control<'a>(page: &'a str, name: &str) -> &'a str {
    let at = page.find(&format!(" name=\"{name}\"")).unwrap_or_else(|| panic!("a control named {name}: {page}"));
    let start = page[..at].rfind('<').unwrap();
    let end = at + page[at..].find('>').unwrap();
    &page[start..=end]
}

/// The text of the attribute `mark` on `tag`, unescaped, or `None`.
fn mark(tag: &str, mark: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {mark}=\""))?;
    let text = rest.split('"').next()?;
    Some(text.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

/// The form's fields as form-encoded text, `changed` in place of what
/// [`GOOD`] holds for those names. A value is sent as written, so it must
/// already be encoded.
fn form_text(changed: &[(&str, &str)]) -> String {
    let fields: Vec<String> = GOOD
        .iter()
        .map(|(name, good)| {
            let value = changed.iter().find(|(field, _)| field == name).map_or(*good, |(_, value)| *value);
            format!("{name}={value}")
        })
        .collect();
    format!("corvid_csrf=&{}", fields.join("&"))
}

const FORM: &str = "application/x-www-form-urlencoded";

/// The sentence the refusal `answer` says for the value at `path`.
fn told(answer: &serde_json::Value, path: &str) -> String {
    let entry = answer["refused"].as_array().and_then(|entries| entries.iter().find(|entry| entry["path"] == path));
    entry.unwrap_or_else(|| panic!("`{path}` is refused: {answer}"))["message"].as_str().unwrap().to_string()
}

fn page_of(app: &Served, server: &str) -> String {
    let (status, _, page) = serve_support::request(app.port, "GET", "/form", "", &browser()).expect("the server answers");
    assert_eq!(status, 200, "{server}: {page}");
    page.as_str().expect("a page").to_string()
}

/// Readiness item 867. Each amount field, the amount its sentence shows,
/// which its own rule accepts.
const SUCH_AS: [(&str, &str); 5] = [("tip", "12.5"), ("fee", "100"), ("units", "12"), ("plain", "12.50"), ("spare", "12.5")];

#[test]
fn the_amount_a_field_is_told_to_write_is_one_its_rule_accepts_on_both_servers() {
    let mut pages = Vec::new();
    for (server, app) in both_servers() {
        let page = page_of(&app, server);
        for (field, such_as) in SUCH_AS {
            let sentence = format!("Write an amount such as {such_as}.");
            // The form says it before anything is sent.
            assert_eq!(mark(control(&page, field), UNREADABLE).as_deref(), Some(sentence.as_str()), "{server}: {field}: {}", control(&page, field));
            // The server says it for text that is no amount, in a form to
            // a route and to an action.
            for path in ["/orders", "/actions/order"] {
                let (status, _, refused) = serve_support::request_as(app.port, "POST", path, FORM, &form_text(&[(field, "12%2C50")]), &[]).expect("the server answers");
                assert_eq!(status, 400, "{server}, {path}, {field}: {refused}");
                assert_eq!(told(&refused, field), sentence, "{server}, {path}, {field}: {refused}");
            }
            // The amount shown is accepted when it is sent.
            let (status, _, accepted) = serve_support::request_as(app.port, "POST", "/orders", FORM, &form_text(&[(field, such_as)]), &[]).expect("the server answers");
            assert_eq!(status, 200, "{server}: {field}={such_as} is accepted: {accepted}");
        }
        // A required amount left empty is told the same.
        let (_, _, refused) = serve_support::request_as(app.port, "POST", "/orders", FORM, &form_text(&[("tip", "")]), &[]).expect("the server answers");
        assert_eq!(told(&refused, "tip"), "Write an amount such as 12.5.", "{server}: {refused}");

        // In a JSON body: text that is no amount, and a JSON number.
        let body = serde_json::json!({"tip": "12,50", "fee": 150.0, "units": "many", "plain": "x", "spare": 1.25, "name": "Ada", "code": "", "title": "Tea", "story": ""});
        let (status, _, refused) = serve_support::request(app.port, "POST", "/actions/order", &body.to_string(), &[]).expect("the server answers");
        assert_eq!(status, 400, "{server}: {refused}");
        for (field, sentence) in [
            ("tip", "Write an amount such as 12.5."),
            ("fee", "Write an amount as text, such as \"100\"."),
            ("units", "Write an amount such as 12."),
            ("plain", "Write an amount such as 12.50."),
            ("spare", "Write an amount as text, such as \"12.5\"."),
        ] {
            assert_eq!(told(&refused, field), sentence, "{server}: {field}: {refused}");
        }

        // An action's own parameter, sent in a form and in JSON.
        let (status, _, refused) = serve_support::request_as(app.port, "POST", "/actions/weigh", FORM, "corvid_csrf=&grams=heavy&label=Tea", &[]).expect("the server answers");
        assert_eq!((status, told(&refused, "grams").as_str()), (400, "Write an amount such as 12.5."), "{server}: {refused}");
        let (status, _, refused) = serve_support::request(app.port, "POST", "/actions/weigh", r#"{"grams": "heavy", "label": "Tea"}"#, &[]).expect("the server answers");
        assert_eq!((status, told(&refused, "grams").as_str()), (400, "Write an amount such as 12.5."), "{server}: {refused}");

        // A refused form drawn again says it under the field and in the
        // control's own check.
        let (status, _, again) = serve_support::request_as(app.port, "POST", "/orders", FORM, &form_text(&[("tip", "abc"), ("units", "abc")]), &browser()).expect("the server answers");
        assert_eq!(status, 400, "{server}: {again}");
        let again = again.as_str().unwrap_or_else(|| panic!("{server}: a page, not {again}")).to_string();
        for (field, such_as) in [("tip", "12.5"), ("units", "12")] {
            let sentence = format!("Write an amount such as {such_as}.");
            assert!(again.contains(&format!("<p id=\"corvid-refused-{field}\" class=\"corvid-refused\">{sentence}</p>")), "{server}: {field}: {again}");
            assert_eq!(mark(control(&again, field), UNREADABLE).as_deref(), Some(sentence.as_str()), "{server}: {field}: {again}");
        }
        pages.push(page);
    }
    assert_eq!(pages[0], pages[1], "the built server draws the form `corvid serve` draws");
}

const RULE: &str = "data-corvid-refused";

/// One emoji: one character to the server, two UTF-16 units to a browser's
/// `maxlength`.
const EMOJI: &str = "%F0%9F%98%80";

/// Readiness item 873. Each text field, the least and most characters its
/// rule allows, the check its control carries and the sentence it says.
const LENGTHS: [(&str, usize, usize, &str, &str); 5] = [
    ("name", 2, 20, r#" required minlength="2" pattern="[\s\S]{2,20}" "#, "Write text of 2 to 20 characters."),
    ("code", 0, 8, r#"<input pattern="[\s\S]{0,8}" "#, "Write text of at most 8 characters."),
    ("title", 1, 30, r#" required minlength="1" pattern="(?=[\s\S]{1,30}$)[\s\S]*\S[\s\S]*" "#, "Write text of 1 to 30 characters that is not blank."),
    ("story", 0, 200, r#"<textarea rows="1" data-corvid-grows data-corvid-pattern="[\s\S]{0,200}" "#, "Write text of at most 200 characters."),
    ("nick", 2, 5, r#"<input minlength="2" pattern="[\s\S]{2,5}" "#, "Write text of 2 to 5 characters."),
];

#[test]
fn a_text_rules_length_reaches_the_browser_as_the_server_holds_it_on_both_servers() {
    let mut pages = Vec::new();
    for (server, app) in both_servers() {
        let page = page_of(&app, server);
        // No `maxlength`: it counts an emoji as two characters, so it
        // would refuse text the server accepts.
        assert!(!page.contains("maxlength"), "{server}: {page}");
        let sent = |field: &str, text: &str| {
            let (status, _, answer) = serve_support::request_as(app.port, "POST", "/orders", FORM, &form_text(&[(field, text)]), &[]).expect("the server answers");
            (status, answer)
        };
        for (field, least, most, check, sentence) in LENGTHS {
            let drawn = control(&page, field);
            assert!(drawn.contains(check), "{server}: {field} carries `{check}`: {drawn}");
            assert_eq!(mark(drawn, RULE).as_deref(), Some(sentence), "{server}: {field}: {drawn}");
            // A box of several lines has no `pattern` of HTML's.
            assert_eq!(drawn.contains(" pattern="), field != "story", "{server}: {field}: {drawn}");
            // The lengths the control carries are the ones the server
            // holds the field to, counted in characters: the most is
            // accepted and one more refused, in letters and in emoji.
            for one in ["x", EMOJI] {
                let (status, answer) = sent(field, &one.repeat(most));
                assert_eq!(status, 200, "{server}: {field} takes {most} of {one}: {answer}");
                let (status, answer) = sent(field, &one.repeat(most + 1));
                assert_eq!((status, told(&answer, field).as_str()), (400, sentence), "{server}: {field} refuses {} of {one}: {answer}", most + 1);
                if least >= 2 {
                    let (status, answer) = sent(field, &one.repeat(least - 1));
                    assert_eq!((status, told(&answer, field).as_str()), (400, sentence), "{server}: {field} refuses {} of {one}: {answer}", least - 1);
                }
            }
        }
        pages.push(page);
    }
    assert_eq!(pages[0], pages[1], "the built server draws the form `corvid serve` draws");
}

/// Readiness item 893. A refused field is marked and tied to the sentence
/// that says why, on the form the server draws again, and the script that
/// marks a field when a refusal is shown without loading the page again is
/// the same file on both servers.
#[test]
fn a_refused_field_is_marked_and_described_by_its_sentence_on_both_servers() {
    let mut drawn_again = Vec::new();
    let mut scripts = Vec::new();
    for (server, app) in both_servers() {
        for path in ["/orders", "/actions/order"] {
            let body = form_text(&[("tip", "1.55"), ("name", "A")]);
            let (status, _, again) = serve_support::request_as(app.port, "POST", path, FORM, &body, &browser()).expect("the server answers");
            assert_eq!(status, 400, "{server}, {path}: {again}");
            let again = again.as_str().unwrap_or_else(|| panic!("{server}, {path}: a page, not {again}")).to_string();
            for (field, sentence) in [("tip", "Write an amount with at most 1 decimal place."), ("name", "Write text of 2 to 20 characters.")] {
                let refused = control(&again, field);
                assert!(refused.contains(r#" aria-invalid="true""#), "{server}, {path}: {field}: {refused}");
                let described_by = mark(refused, "aria-describedby").unwrap_or_else(|| panic!("{server}, {path}: {field} is described: {refused}"));
                assert!(again.contains(&format!("<p id=\"{described_by}\" class=\"corvid-refused\">{sentence}</p>")), "{server}, {path}: {field} is described by its sentence: {again}");
            }
            // Focus starts on the first refused field, and a field that
            // was not refused carries no mark.
            assert!(control(&again, "tip").contains(" autofocus") && !control(&again, "name").contains(" autofocus"), "{server}, {path}: {again}");
            for accepted in ["fee", "code", "story"] {
                let kept = control(&again, accepted);
                assert!(!kept.contains("aria-invalid") && !kept.contains("aria-describedby"), "{server}, {path}: {accepted}: {kept}");
            }
            drawn_again.push(again);
        }
        // The forms script and the module that marks a refused field.
        let page = page_of(&app, server);
        assert!(page.contains(corvid_runtime::page_forms::FORMS_SCRIPT_PATH), "{server}: {page}");
        for name in [corvid_runtime::page_forms::FORMS_SCRIPT_NAME, "refusals-shown.js", "refusals-clear.js", "form-checks.js"] {
            let (status, _, script) = serve_support::request(app.port, "GET", &format!("/target/wasm/{name}"), "", &[]).expect("the server answers");
            assert_eq!(status, 200, "{server}: {name}: {script}");
            scripts.push((name, script.as_str().expect("a script").to_string()));
        }
    }
    let (served, built) = drawn_again.split_at(2);
    assert_eq!(served, built, "the built server draws a refused form as `corvid serve` does");
    let (served, built) = scripts.split_at(scripts.len() / 2);
    assert_eq!(served, built, "the built server sends the scripts `corvid serve` sends");
    // The module is the one file both servers send, and the forms script
    // loads it.
    let shown = corvid_runtime::page_forms::FORMS_SCRIPT_IMPORTS.iter().find(|(name, _)| *name == "refusals-shown.js").expect("the module is sent with the forms script").1;
    assert_eq!(served[1].1, shown);
    assert!(served[0].1.contains("from \"./refusals-shown.js\"") && shown.contains("aria-invalid") && shown.contains("aria-describedby"));
}
