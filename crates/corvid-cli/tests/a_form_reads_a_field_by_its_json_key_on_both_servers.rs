//! A form and a query string read a field by its JSON key, as a JSON body
//! does, on `corvid serve` and on a built server alike
//! (docs/proposals/a-form-reads-a-field-by-its-json-key.md). So a program
//! can declare a field somebody else names, such as the token a captcha
//! puts in a form (`cf-turnstile-response`). Each request goes to both
//! servers and the two answers are compared whole.
//!
//! A text sent under the field's Corvid name is still read, since a page
//! written by hand or an earlier generated client may send it; one sent
//! under both names is refused as given twice.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command};

const BLOG: &str = r#"calc is_a_token(token: String) -> Bool:
    return token.starts_with("tok-")

type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String where not_blank
    @json(key: "replyTo")
    reply_to: Option<Int> where between(1, 100)

type Ticked:
    @json(key: "g-recaptcha-response")
    token: String where is_a_token else "Tick the box"
    note: String where not_blank

@json(case: camel)
type Search:
    word: String
    per_page: Option<Int> where between(1, 100)

action add_comment(new: NewComment) -> NewComment requires anyone:
    return new

action tick(new: Ticked) -> String requires anyone:
    return new.token

action rename(note_id: Int, title: String where not_blank) -> String requires anyone:
    return title

action hold_comment(new: NewComment) -> Result<String, Refused> requires anyone:
    captcha = NewComment.captcha.check(new.captcha.replace("spent", ""))?
    return Ok(captcha)

traces: none

server blog:
    page language: "en"

    route GET "/blank" -> html:
        return form_for("POST /comments", "Send") + form_for(add_comment, "Add")

    route GET "/filled" -> html:
        first = NewComment("Ana", "tok-1", Some(7))
        return form_for("POST /comments", first, "Send") + form_for(add_comment, first, "Add") + button_for(add_comment, first, "Again")

    route GET "/link" -> json String:
        return address_for("GET /search", Search("red fox", Some(5)))

    route POST "/comments" form NewComment -> json NewComment:
        return body

    route POST "/comments.json" body NewComment -> json NewComment:
        return body

    route POST "/ticked" form Ticked -> json Ticked:
        return body

    route GET "/search" query Search -> json Search:
        return query
"#;

struct Running {
    child: Child,
    port: u16,
    #[allow(dead_code)]
    dir: tempfile::TempDir,
}

impl Running {
    fn start(build: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), BLOG).unwrap();
        let mut command = if build {
            serve_support::built_server(dir.path())
        } else {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
            command
        };
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running { child, port, dir }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";

/// Both servers, asked the same thing: the one answer they give.
struct Both(Running, Running);

impl Both {
    fn ask(&self, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> (u16, Value) {
        let ask = |server: &Running| {
            let (status, _, answer) = serve_support::request_as(server.port, method, path, content_type, body, headers).expect("the server answers");
            (status, answer)
        };
        let (served, built) = (ask(&self.0), ask(&self.1));
        assert_eq!(served, built, "{method} {path} `{body}`: corvid serve, then the built server");
        served
    }

    fn get(&self, path: &str) -> (u16, Value) {
        self.ask("GET", path, JSON, "", &[])
    }

    fn form(&self, path: &str, body: &str) -> (u16, Value) {
        self.ask("POST", path, FORM, body, &[])
    }

    /// The page a person's browser is answered with.
    fn page(&self, path: &str, body: &str) -> (u16, String) {
        let browser = [("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/blank".to_string())];
        let (status, page) = self.ask("POST", path, FORM, body, &browser);
        (status, page.as_str().unwrap_or_else(|| panic!("a page, not {page}")).to_string())
    }
}

/// The names of the controls a page draws, without the form's own.
fn controls(page: &str) -> Vec<&str> {
    page.split(" name=\"").skip(1).filter_map(|rest| rest.split('"').next()).filter(|name| *name != "viewport" && !name.starts_with("corvid_")).collect()
}

/// `(path, label, message)` of each refused value.
fn refused(answer: &Value) -> Vec<(&str, &str, &str)> {
    let entries = answer["refused"].as_array().unwrap_or_else(|| panic!("a refusal, not {answer}"));
    entries.iter().map(|entry| (entry["path"].as_str().unwrap(), entry["label"].as_str().unwrap(), entry["message"].as_str().unwrap())).collect()
}

const CAPTCHA: &str = "cf-turnstile-response";
const TICK_PATH: &str = "[\"g-recaptcha-response\"]";
/// Its place, as every refusal's `path` spells a key that is no plain name.
const CAPTCHA_PATH: &str = "[\"cf-turnstile-response\"]";

#[test]
fn a_form_and_a_query_read_a_field_by_its_json_key_on_both_servers() {
    let both = Both(Running::start(false), Running::start(true));
    let ana = json!({ "name": "Ana", CAPTCHA: "tok-1", "replyTo": 7 });

    // The same field, by the same name, in JSON and in each kind of form.
    assert_eq!(both.ask("POST", "/comments.json", JSON, &ana.to_string(), &[]), (200, ana.clone()));
    let by_key = "name=Ana&cf-turnstile-response=tok-1&replyTo=7";
    assert_eq!(both.form("/comments", by_key), (200, ana.clone()));
    assert_eq!(both.form("/actions/add_comment", by_key), (200, ana.clone()));
    assert_eq!(both.form("/actions/rename", "note_id=3&title=Hi"), (200, json!("Hi")), "a parameter is its name, in JSON and in a form");

    // The Corvid name is read as it was; both names are one field.
    let by_name = "name=Ana&captcha=tok-1&reply_to=7";
    assert_eq!(both.form("/comments", by_name), (200, ana.clone()));
    assert_eq!(both.form("/actions/add_comment", by_name), (200, ana.clone()));
    for path in ["/comments", "/actions/add_comment"] {
        let (status, answer) = both.form(path, "name=Ana&captcha=tok-1&cf-turnstile-response=tok-2");
        assert_eq!((status, refused(&answer)), (400, vec![(CAPTCHA_PATH, "Captcha", "Give one value here.")]), "{path}");
    }

    // The JSON body's own refusal, which a form's is held to.
    let (_, answer) = both.ask("POST", "/comments.json", JSON, &json!({ "name": "Ana", "replyTo": 700 }).to_string(), &[]);
    assert_eq!(refused(&answer), [(CAPTCHA_PATH, "Captcha", "Fill this in."), ("replyTo", "Reply to", "Write a number between 1 and 100.")]);

    // A refusal calls the field what a JSON body's does, whatever refused
    // it and whichever name it came under, with the label made from the
    // field's name.
    for path in ["/comments", "/actions/add_comment"] {
        for body in ["name=Ana&cf-turnstile-response=&replyTo=700", "name=Ana&captcha=&reply_to=700"] {
            let (status, answer) = both.form(path, body);
            let expected = vec![(CAPTCHA_PATH, "Captcha", "Write text that is not blank."), ("replyTo", "Reply to", "Write a number between 1 and 100.")];
            assert_eq!((status, refused(&answer)), (400, expected), "{path} {body}");
        }
        let (_, answer) = both.form(path, "name=Ana&replyTo=seven");
        assert_eq!(refused(&answer), [(CAPTCHA_PATH, "Captcha", "Fill this in."), ("replyTo", "Reply to", "Write a whole number.")], "{path}");
        assert_eq!(answer["refused"][0]["missing"], json!(true));
    }
    for body in ["g-recaptcha-response=no&note=", "token=no&note="] {
        let (status, answer) = both.form("/ticked", body);
        assert_eq!((status, refused(&answer)), (400, vec![(TICK_PATH, "Token", "Tick the box"), ("note", "Note", "Write text that is not blank.")]), "{body}");
        let alone = body.replace("note=", "note=x");
        let (status, answer) = both.form("/ticked", &alone);
        assert_eq!((status, refused(&answer)), (400, vec![(TICK_PATH, "Token", "Tick the box")]), "{alone}: the calc rule alone refuses");
    }

    // The same rule refusing the same field in a JSON body: one place, one
    // label and one sentence.
    let (status, answer) = both.ask("POST", "/actions/tick", JSON, &json!({ "g-recaptcha-response": "no", "note": "x" }).to_string(), &[]);
    assert_eq!((status, refused(&answer)), (400, vec![(TICK_PATH, "Token", "Tick the box")]));

    // Every form Corvid draws sends the key, and holds the value it is given.
    let (status, blank) = both.get("/blank");
    assert_eq!((status, controls(blank.as_str().unwrap())), (200, ["name", CAPTCHA, "replyTo"].repeat(2)), "{blank}");
    let (status, filled) = both.get("/filled");
    let filled = filled.as_str().unwrap_or_else(|| panic!("a page, not {filled}"));
    assert_eq!((status, controls(filled)), (200, ["name", CAPTCHA, "replyTo"].repeat(3)), "{filled}");
    assert_eq!(filled.matches("name=\"cf-turnstile-response\" value=\"tok-1\"").count(), 3, "{filled}");

    // A refused form comes back holding what was typed under either name,
    // with each sentence at its field, and sending it corrected works.
    for path in ["/comments", "/actions/add_comment"] {
        for body in ["name=&cf-turnstile-response=tok-1&replyTo=700", "name=&captcha=tok-1&reply_to=700"] {
            let (status, page) = both.page(path, body);
            assert_eq!((status, controls(&page)), (400, vec!["name", CAPTCHA, "replyTo"]), "{path} {body}: {page}");
            assert!(page.contains("name=\"cf-turnstile-response\" value=\"tok-1\"") && page.contains("name=\"replyTo\" value=\"700\""), "{path} {body}: {page}");
            assert!(page.contains(">Captcha<input") && page.contains(">Reply to<input"), "{path} {body}: {page}");
            assert!(page.contains("<p id=\"corvid-refused-replyTo\" class=\"corvid-refused\">Write a number between 1 and 100.</p>"), "{path} {body}: {page}");
        }
    }

    // A rule of the program's own refuses at the control too.
    let (status, page) = both.page("/ticked", "g-recaptcha-response=no&note=x");
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("<p id=\"corvid-refused-g-recaptcha-response\" class=\"corvid-refused\">Tick the box</p>"), "{page}");

    // A refusal the action returns names the field by its Corvid name; the
    // form that comes back shows it at the control that sends the field.
    let (status, page) = both.page("/actions/hold_comment", "name=Ana&cf-turnstile-response=spent");
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("<p id=\"corvid-refused-cf-turnstile-response\" class=\"corvid-refused\">Write text that is not blank.</p>"), "{page}");

    // A query is read, linked to and refused by the same name.
    let found = json!({ "word": "red fox", "perPage": 5 });
    let (_, link) = both.get("/link");
    assert_eq!(link, json!("/search?word=red%20fox&perPage=5"));
    assert_eq!(both.get(link.as_str().unwrap()), (200, found.clone()));
    assert_eq!(both.get("/search?word=red+fox&per_page=5"), (200, found));
    let (status, answer) = both.get("/search?word=fox&perPage=500");
    assert_eq!((status, refused(&answer)), (400, vec![("perPage", "Per page", "Write a number between 1 and 100.")]));
}
