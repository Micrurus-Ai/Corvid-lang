//! A generated form's own check, before anything is sent, says the
//! sentence the server's refusal says for the same text (readiness item
//! 245). Each control `form_for` draws carries, in `data-corvid-refused`,
//! the sentence its rule is refused with when the browser checks that rule,
//! and in `data-corvid-unreadable` the sentence for text that is no value
//! of its kind; the forms script gives the browser the one that fits.
//!
//! Each test runs on `corvid serve`, which runs the program on the
//! interpreter, and on the server `corvid build --target=server` builds as
//! native code: every sentence a control carries is posted for, and the
//! server's refusal of that field must say it, word for word. A refused
//! form drawn again carries the same sentences and loads the same script.
//! What a browser does with them is held by
//! `scripts/verify_form_check_says_the_rules_words.py`.

mod serve_support;

use std::process::{Child, Command};

const SHOP: &str = r#"calc is_saturday(day: String) -> Bool:
    return day == "2027-03-13"

choice Shade:
    Light
    Dark

type Order:
    seats: Int where between(1, 99)
    name: String where len_between(2, 40)
    code: String where len_between(1, 8) else "Write a code of up to 8 letters."
    day: String where is_saturday else "Write the date as 2027-03-13."
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    price: Decimal where at_most_places(2)
    pinned: Bool
    shade: Shade

type Tip:
    copies: Int where between(1, 9)

action tip(tip: Tip) -> String requires anyone:
    return "thanks"

traces: none

server shop:
    route GET "/form" -> html:
        return form_for("POST /orders", "Order") + form_for(tip, "Tip")

    route POST "/orders" form Order -> html:
        return body.name
"#;

/// A form that holds a value of every field the server accepts.
const GOOD: [(&str, &str); 9] = [
    ("seats", "5"),
    ("name", "Ada"),
    ("code", "AB"),
    ("day", "2027-03-13"),
    ("note", ""),
    ("age", ""),
    ("price", "1.50"),
    ("pinned", "true"),
    ("shade", "Light"),
];

const RULE: &str = "data-corvid-refused";
const UNREADABLE: &str = "data-corvid-unreadable";

/// Each text a browser's own check refuses, the field it is sent in, and
/// which of the control's sentences that check says.
const REFUSED: &[(&str, &str, &str)] = &[
    ("seats", "100", RULE),
    ("seats", "0", RULE),
    ("seats", "", UNREADABLE),
    ("seats", "7.5", UNREADABLE),
    ("name", "A", RULE),
    ("name", "", RULE),
    ("code", "", RULE),
    ("code", "ABCDEFGHI", RULE),
    ("day", "", RULE),
    ("day", "2027-03-14", RULE),
    // 81 characters: the browser checks the longest length of an optional
    // text too, by its pattern, and says the sentence the server says.
    ("note", concat!("xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx", "xxxxxxxxx"), RULE),
    ("age", "151", RULE),
    ("age", "old", UNREADABLE),
    ("price", "1.555", RULE),
    ("price", "a lot", UNREADABLE),
    ("price", "", UNREADABLE),
    ("pinned", "", UNREADABLE),
    ("shade", "", UNREADABLE),
];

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

fn browser() -> Vec<(String, String)> {
    vec![("Accept".to_string(), "text/html,application/xhtml+xml,*/*;q=0.8".to_string()), ("Referer".to_string(), "http://localhost/form".to_string())]
}

/// The opening tag of the control named `name` in `page`.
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

fn form_text(field: &str, text: &str) -> String {
    let fields: Vec<String> = GOOD
        .iter()
        .map(|(name, good)| {
            let value = if *name == field { text } else { good };
            format!("{name}={}", value.replace(' ', "+"))
        })
        .collect();
    format!("corvid_csrf=&{}", fields.join("&"))
}

#[test]
fn every_sentence_a_form_says_before_it_is_sent_is_the_one_the_server_refuses_with_on_both_servers() {
    let mut pages = Vec::new();
    for (server, app) in [("corvid serve", served()), ("the built server", built())] {
        let (status, _, page) = serve_support::request(app.port, "GET", "/form", "", &browser()).expect("the server answers");
        assert_eq!(status, 200, "{server}: {page}");
        let page = page.as_str().expect("a page").to_string();
        assert!(page.contains(corvid_runtime::page_forms::FORMS_SCRIPT_PATH), "{server}: the form loads the script that words its check: {page}");

        // What each control carries, as drawn.
        let said = |field: &str, which: &str| mark(control(&page, field), which);
        assert_eq!(said("seats", RULE).as_deref(), Some("Write a number between 1 and 99."), "{server}");
        assert_eq!(said("seats", UNREADABLE).as_deref(), Some("Write a whole number."), "{server}");
        assert_eq!(said("code", RULE).as_deref(), Some("Write a code of up to 8 letters."), "{server}");
        assert_eq!(said("day", RULE).as_deref(), Some("Write the date as 2027-03-13."), "{server}");
        assert_eq!(said("age", RULE).as_deref(), Some("Write an age from 0 to 150"), "{server}");
        assert_eq!(said("price", RULE).as_deref(), Some("Write an amount with at most 2 decimal places."), "{server}");
        assert_eq!(said("copies", RULE).as_deref(), Some("Write a number between 1 and 9."), "{server}");
        // Text is never unreadable. `code`'s longest length is checked by
        // the browser too, by its pattern, in the author's words.
        for text in ["name", "code", "day", "note"] {
            assert_eq!(said(text, UNREADABLE), None, "{server}: {text}");
        }
        // The browser's own checks stay, so the form refuses with no script.
        for (field, check) in [("seats", "min=\"1\" max=\"99\""), ("name", "minlength=\"2\""), ("day", " required"), ("note", "minlength=\"1\"")] {
            assert!(control(&page, field).contains(check), "{server}: {field} keeps `{check}`: {}", control(&page, field));
        }

        // Every sentence is the one the server's refusal says for the field.
        for (field, text, which) in REFUSED {
            let expected = said(field, which).unwrap_or_else(|| panic!("{server}: {field} carries {which}: {}", control(&page, field)));
            let body = form_text(field, text);
            let (status, _, refused) =
                serve_support::request_as(app.port, "POST", "/orders", "application/x-www-form-urlencoded", &body, &[]).expect("the server answers");
            assert_eq!(status, 400, "{server}, {field}={text:?}: {refused}");
            let entry = refused["refused"].as_array().and_then(|entries| entries.iter().find(|entry| entry["path"] == *field));
            let entry = entry.unwrap_or_else(|| panic!("{server}, {field}={text:?}: the field is refused: {refused}"));
            assert_eq!(entry["message"].as_str(), Some(expected.as_str()), "{server}, {field}={text:?}: the form said {expected:?} before sending: {refused}");
        }
        // An action's form, too.
        for (text, which) in [("10", RULE), ("", UNREADABLE)] {
            let expected = said("copies", which).unwrap();
            let body = format!("corvid_csrf=&copies={text}");
            let (status, _, refused) =
                serve_support::request_as(app.port, "POST", "/actions/tip", "application/x-www-form-urlencoded", &body, &[]).expect("the server answers");
            assert_eq!(status, 400, "{server}, copies={text:?}: {refused}");
            assert_eq!(refused["refused"][0]["message"].as_str(), Some(expected.as_str()), "{server}, copies={text:?}: {refused}");
        }

        // A refused form drawn again carries the same sentences and loads
        // the script, for a route's form and an action's.
        for (path, body, fields) in [
            ("/orders", form_text("seats", "100"), &["seats", "name", "code", "day", "age", "price", "pinned", "shade"][..]),
            ("/actions/tip", "corvid_csrf=&copies=10".to_string(), &["copies"][..]),
        ] {
            let (status, _, again) = serve_support::request_as(app.port, "POST", path, "application/x-www-form-urlencoded", &body, &browser()).expect("the server answers");
            assert_eq!(status, 400, "{server}, {path}: {again}");
            let again = again.as_str().unwrap_or_else(|| panic!("{server}, {path}: a page, not {again}")).to_string();
            assert!(again.contains(corvid_runtime::page_forms::FORMS_SCRIPT_PATH), "{server}, {path}: the form drawn again loads the script: {again}");
            for field in fields {
                for which in [RULE, UNREADABLE] {
                    assert_eq!(mark(control(&again, field), which), said(field, which), "{server}, {path}: {field} {which}: {again}");
                }
            }
        }
        pages.push(page);
    }
    assert_eq!(pages[0], pages[1], "the built server draws the form `corvid serve` draws");
}
