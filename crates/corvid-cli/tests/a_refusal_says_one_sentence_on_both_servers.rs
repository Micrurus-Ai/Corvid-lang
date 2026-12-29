//! A refused value is told one sentence, the same on a built server as
//! under `corvid serve`, and the same for a form, a query, a JSON body, a
//! path and an action's input (docs/proposals/one-shape-for-a-refused-input.md,
//! slice 3). Each request goes to both servers, the two answers are
//! compared whole, and the words are held as written here: an entry's
//! `message`, `detail`, and the page a browser's form gets back.

mod serve_support;

use corvid_public_json::refused_input::{BESIDE_THE_LIST, OLDER_KEYS};
use serde_json::json;
use std::process::{Child, Command};

const WORKSHOP: &str = r#"import "./club" use NewBook

calc is_workshop_date(day: String) -> Bool:
    return day == "2027-03-13"

type NewSignUp:
    name: String shown as "Your name" where len_between(1, 40) and not_blank
    date: String shown as "Which Saturday" where is_workshop_date else "Write the date as 2027-03-13."
    seats: Int where between(1, 6)
    code: String where is_workshop_date

action sign_up(new: NewSignUp) -> String requires anyone:
    return new.name

action tip(copies: Int where between(1, 9), note: String) -> String requires anyone:
    return note

action rename(title: String) -> String requires anyone:
    return title

action suggest_book(new: NewBook) -> String requires anyone:
    return new.title

traces: none

server workshop:
    route POST "/sign-ups" form NewSignUp -> html:
        return body.name

    route POST "/sign-ups.json" body NewSignUp -> json String:
        return body.name

    route GET "/price" query NewSignUp -> json String:
        return query.name

    route GET "/seats/{row: Int}" -> json Int:
        return path.row
"#;

/// A server, its port, and the folder it runs in, removed only once the
/// server is stopped.
struct Running(Child, u16, #[allow(dead_code)] tempfile::TempDir);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A record declared in another file and imported with `use`, as a tester's
/// program had it when a built server answered it differently (readiness 667).
const CLUB: &str = r#"public type NewBook:
    title: String where len_between(1, 120) and not_blank
    by: String shown as "Who suggests it" where len_between(1, 60) and not_blank
    pages: Int where between(1, 5000)
"#;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), WORKSHOP).unwrap();
    std::fs::write(dir.path().join("club.cor"), CLUB).unwrap();
    dir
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

const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";

/// What one request is answered: its status and its JSON, or its page.
fn ask(port: u16, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> (u16, serde_json::Value) {
    let (status, _, value) = serve_support::request_as(port, method, path, content_type, body, headers).expect("the server answers");
    (status, value)
}

/// Each refused value's path and sentence, in the order of the list.
fn said(refused: &serde_json::Value) -> Vec<(String, String)> {
    let entries = refused["refused"].as_array().unwrap_or_else(|| panic!("a refused list: {refused}"));
    entries.iter().map(|entry| (entry["path"].as_str().unwrap().to_string(), entry["message"].as_str().unwrap().to_string())).collect()
}

fn pairs<const N: usize>(pairs: [(&str, &str); N]) -> Vec<(String, String)> {
    pairs.iter().map(|(path, message)| (path.to_string(), message.to_string())).collect()
}

#[test]
fn a_refusal_says_one_sentence_on_both_servers() {
    let (served, built) = (served(), built());
    let text = "name=&date=tomorrow&seats=0&code=x";
    let sent = json!({"name": "", "date": "tomorrow", "seats": 0, "code": "x"});
    // Every refusal of the record, in the order it is read.
    let every = pairs([
        ("name", "Write text of 1 to 40 characters that is not blank."),
        ("date", "Write the date as 2027-03-13."),
        ("seats", "Write a number between 1 and 6."),
        ("code", "This value is not accepted."),
    ]);
    let every_detail = "`name`: Write text of 1 to 40 characters that is not blank. (3 more values were refused.)";
    // The request, what each refused value is told, and `detail`.
    let requests: Vec<(&str, &str, String, &str, String, Vec<(String, String)>, &str)> = vec![
        ("a route's form", "POST", "/sign-ups".into(), FORM, text.into(), every.clone(), every_detail),
        ("a route's query", "GET", format!("/price?{text}"), FORM, String::new(), every.clone(), every_detail),
        ("a route's JSON body", "POST", "/sign-ups.json".into(), JSON, sent.to_string(), every.clone(), every_detail),
        ("an action's form", "POST", "/actions/sign_up".into(), FORM, text.into(), every.clone(), every_detail),
        ("an action's JSON input", "POST", "/actions/sign_up".into(), JSON, sent.to_string(), every.clone(), every_detail),
        // One refusal of each kind alone: `detail` counts nothing more.
        (
            "a built-in rule alone, in a form",
            "POST",
            "/sign-ups".into(),
            FORM,
            "name=Bo&date=2027-03-13&seats=0&code=2027-03-13".into(),
            pairs([("seats", "Write a number between 1 and 6.")]),
            "`seats`: Write a number between 1 and 6.",
        ),
        (
            "a built-in rule alone, in JSON",
            "POST",
            "/sign-ups.json".into(),
            JSON,
            json!({"name": "Bo", "date": "2027-03-13", "seats": 0, "code": "2027-03-13"}).to_string(),
            pairs([("seats", "Write a number between 1 and 6.")]),
            "`seats`: Write a number between 1 and 6.",
        ),
        (
            "a rule of the program's own alone, in a form",
            "POST",
            "/sign-ups".into(),
            FORM,
            "name=Bo&date=tomorrow&seats=2&code=2027-03-13".into(),
            pairs([("date", "Write the date as 2027-03-13.")]),
            "`date`: Write the date as 2027-03-13.",
        ),
        (
            "a rule of the program's own alone, in JSON to an action",
            "POST",
            "/actions/sign_up".into(),
            JSON,
            json!({"name": "Bo", "date": "tomorrow", "seats": 2, "code": "2027-03-13"}).to_string(),
            pairs([("date", "Write the date as 2027-03-13.")]),
            "`date`: Write the date as 2027-03-13.",
        ),
        (
            "a rule with no `else`, in a query",
            "GET",
            "/price?name=Bo&date=2027-03-13&seats=2&code=x".into(),
            FORM,
            String::new(),
            pairs([("code", "This value is not accepted.")]),
            "`code`: This value is not accepted.",
        ),
        // A value of the wrong kind, a whole number with a point, and
        // fields left out, each the same in a form and in JSON.
        (
            "text for a number and a field left out, in a form",
            "POST",
            "/sign-ups".into(),
            FORM,
            "name=Bo&date=2027-03-13&seats=two".into(),
            pairs([("seats", "Write a whole number."), ("code", "Fill this in.")]),
            "`seats`: Write a whole number. (1 more value was refused.)",
        ),
        (
            "text for a number and a field left out, in JSON",
            "POST",
            "/sign-ups.json".into(),
            JSON,
            json!({"name": "Bo", "date": "2027-03-13", "seats": "two"}).to_string(),
            pairs([("seats", "Write a whole number."), ("code", "Fill this in.")]),
            "`seats`: Write a whole number. (1 more value was refused.)",
        ),
        (
            "a whole number with a decimal point, in a query",
            "GET",
            "/price?name=Bo&date=2027-03-13&seats=8.0&code=2027-03-13".into(),
            FORM,
            String::new(),
            pairs([("seats", "Write a whole number, with no decimal point.")]),
            "`seats`: Write a whole number, with no decimal point.",
        ),
        (
            "a whole number with a decimal point, in JSON",
            "POST",
            "/sign-ups.json".into(),
            JSON,
            json!({"name": "Bo", "date": "2027-03-13", "seats": 8.0, "code": "2027-03-13"}).to_string(),
            pairs([("seats", "Write a whole number, with no decimal point.")]),
            "`seats`: Write a whole number, with no decimal point.",
        ),
        (
            "a name given twice, in a query",
            "GET",
            "/price?name=Bo&name=Al&date=2027-03-13&seats=2&code=2027-03-13".into(),
            FORM,
            String::new(),
            pairs([("name", "Give one value here.")]),
            "`name`: Give one value here.",
        ),
        (
            "a key the record does not declare, and the body not an object",
            "POST",
            "/sign-ups.json".into(),
            JSON,
            json!({"name": "Bo", "date": "2027-03-13", "seats": 2, "code": "2027-03-13", "seat": 1}).to_string(),
            pairs([("seat", "This is not a field of what is expected here.")]),
            "`seat`: This is not a field of what is expected here.",
        ),
        ("a body that is not an object", "POST", "/sign-ups.json".into(), JSON, json!("Bo").to_string(), pairs([("", "Send an object.")]), "Send an object."),
        // An action's own parameters: a ruled one, and one left out.
        (
            "an action's ruled parameter, in JSON",
            "POST",
            "/actions/tip".into(),
            JSON,
            json!({"copies": 30}).to_string(),
            pairs([("copies", "Write a number between 1 and 9."), ("note", "Fill this in.")]),
            "`copies`: Write a number between 1 and 9. (1 more value was refused.)",
        ),
        (
            "an action's ruled parameter, in a form",
            "POST",
            "/actions/tip".into(),
            FORM,
            "copies=30".into(),
            pairs([("copies", "Write a number between 1 and 9."), ("note", "Fill this in.")]),
            "`copies`: Write a number between 1 and 9. (1 more value was refused.)",
        ),
        // A parameter that is one value, sent a value of another type: it
        // is named by `path` beside the list as its entry names it, where
        // `path` was empty beside an entry that said `title` (readiness 677).
        (
            "an action's parameter of the wrong type, in JSON",
            "POST",
            "/actions/rename".into(),
            JSON,
            json!({"title": 7}).to_string(),
            pairs([("title", "Write text.")]),
            "`title`: Write text.",
        ),
    ];
    for (what, method, path, content_type, body, entries, detail) in &requests {
        let from_serve = ask(served.1, method, path, content_type, body, &[]);
        let from_build = ask(built.1, method, path, content_type, body, &[]);
        assert_eq!(from_serve.0, 400, "{what}: {from_serve:?}");
        assert_eq!(from_serve, from_build, "{what}: the two servers answer alike");
        assert_eq!(&said(&from_build.1), entries, "{what}: {}", from_build.1);
        assert_eq!(from_build.1["detail"], *detail, "{what}: {}", from_build.1);
        // The keys beside the list say what its first entry says, and
        // are the same keys whatever refused the value and however it
        // was sent; the older keys are there only for some kinds
        // (docs/proposals/a-refusal-has-one-shape.md).
        let first = &from_build.1["refused"][0];
        for key in BESIDE_THE_LIST {
            assert!(first[key].is_string(), "{what}: the first entry has `{key}`: {}", from_build.1);
            assert_eq!(from_build.1[key], first[key], "{what}: `{key}` beside the list is the first entry's: {}", from_build.1);
        }
        let always: Vec<&str> = from_build.1.as_object().unwrap().keys().map(String::as_str).filter(|key| !OLDER_KEYS.contains(key)).collect();
        assert_eq!(always, ["detail", "error", "message", "path", "refused", "rule"], "{what}: {}", from_build.1);
        // `expected` and `found` are beside the list whenever the first
        // value's type or a built-in rule refused it, in a form and a
        // query as in JSON (readiness 881); a rule of the program's own
        // has `field` and neither of them.
        let by_own_rule = from_build.1.get("field").is_some();
        for key in ["expected", "found"] {
            assert_eq!(from_build.1[key].is_string(), !by_own_rule, "{what}: `{key}` beside the list: {}", from_build.1);
        }
        // Nothing a person reads names the type, the calc or the value.
        let words = format!("{} {}", from_build.1["detail"], entries.iter().map(|(_, message)| message.as_str()).collect::<Vec<_>>().join(" "));
        for hidden in ["NewSignUp", "is_workshop_date", "tomorrow", "Int", "String"] {
            assert!(!words.contains(hidden), "{what}: a person is shown `{hidden}`: {words}");
        }
    }

    // Refusals of the whole request, and of a path value, which carry no
    // list: `detail` says the same sentence on both servers.
    let whole: [(&str, &str, &str, &str, String, &str); 3] = [
        ("an action's input that is not an object", "POST", "/actions/tip", JSON, json!([1]).to_string(), "Send an object."),
        ("an action's input with a key that is no parameter", "POST", "/actions/tip", JSON, json!({"copies": 3, "note": "x", "tip": 1}).to_string(), "`tip`: This is not a field of what is expected here."),
        ("a path value that is not a whole number", "GET", "/seats/front", JSON, String::new(), "`row`: Write a whole number."),
    ];
    for (what, method, path, content_type, body, detail) in &whole {
        let from_serve = ask(served.1, method, path, content_type, body, &[]);
        let from_build = ask(built.1, method, path, content_type, body, &[]);
        assert_eq!(from_serve, from_build, "{what}: the two servers answer alike");
        assert_eq!((from_build.0, from_build.1["detail"].as_str()), (400, Some(*detail)), "{what}: {}", from_build.1);
    }

    // A body that is not an object, of every other kind, to an action of
    // several parameters, of one parameter, of one record, of one record
    // imported from another file, and a route's JSON body:
    // the same answer from both servers, every key alike (readiness 667).
    for path in ["/actions/tip", "/actions/rename", "/actions/sign_up", "/actions/suggest_book", "/sign-ups.json"] {
        for body in [json!([]), json!([1]), json!("Bo"), json!(3), serde_json::Value::Null] {
            let sent = body.to_string();
            let from_serve = serve_support::request_as(served.1, "POST", path, JSON, &sent, &[]).expect("corvid serve answers");
            let from_build = serve_support::request_as(built.1, "POST", path, JSON, &sent, &[]).expect("the built server answers");
            assert_eq!((from_serve.0, &from_serve.2), (from_build.0, &from_build.2), "`{sent}` to {path}: corvid serve, then the built server");
            assert_eq!(from_build.0, 400, "`{sent}` to {path}: {}", from_build.2);
            assert_eq!(from_build.2["detail"], "Send an object.", "`{sent}` to {path}: {}", from_build.2);
        }
    }

    // The page a browser's form gets back, from both servers: the sentence
    // alone under each field, whose label is drawn above it, and the label
    // with the sentence in the list at the top. One style for both kinds
    // of rule: a rule of the program's own no longer repeats the label
    // under the field, and a built-in rule no longer puts it in front.
    let browser = [("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/".to_string())];
    for path in ["/sign-ups", "/actions/sign_up"] {
        let from_serve = ask(served.1, "POST", path, FORM, text, &browser);
        let from_build = ask(built.1, "POST", path, FORM, text, &browser);
        assert_eq!(from_serve.0, 400, "{path}: {from_serve:?}");
        assert_eq!(from_serve, from_build, "{path}: the two servers draw the same page");
        let page = from_build.1.as_str().unwrap_or_else(|| panic!("{path}: a page, not {}", from_build.1));
        assert!(page.contains("four things to fix</h1>"), "{path}: {page}");
        for (field, label, sentence) in [
            ("name", "Your name", "Write text of 1 to 40 characters that is not blank."),
            ("date", "Which Saturday", "Write the date as 2027-03-13."),
            ("seats", "Seats", "Write a number between 1 and 6."),
            ("code", "Code", "This value is not accepted."),
        ] {
            assert!(page.contains(&format!("<p id=\"corvid-refused-{field}\" class=\"corvid-refused\">{sentence}</p>")), "{path}: under `{field}`: {page}");
            assert!(page.contains(&format!("<li><a href=\"#corvid-field-{field}\">{label}: {sentence}</a></li>")), "{path}: in the list, `{field}`: {page}");
        }
        for old in ["Which Saturday: Write the date as 2027-03-13.</p>", "Your name must be", "is not a number", "must satisfy", "is_workshop_date"] {
            assert!(!page.contains(old), "{path}: the page still says `{old}`: {page}");
        }
    }
}

const SHOP: &str = r#"type Course:
    | Starter
    | Main
    | Dessert

type Order:
    price: Decimal
    course: Course
    seats: Int where between(1, 6)
    floor: Option<Int>

action order(new: Order) -> String requires anyone:
    return "ordered"

traces: none

server shop:
    route POST "/orders" form Order -> html:
        return "ordered"

    route GET "/orders" query Order -> json String:
        return "ordered"

    route POST "/orders.json" body Order -> json String:
        return "ordered"
"#;

fn shop(build: bool) -> Running {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), SHOP).unwrap();
    let mut command = if build {
        serve_support::built_server(dir.path())
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        command
    };
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port, dir)
}

/// Text a form or a query sends for a type whose JSON form is exact text
/// (a `Decimal`, a time, a plain choice) and that is not a value of that
/// type: an amount typed `12,50` (readiness item 233), a course the
/// choice does not have. Both servers say the same sentence for it.
///
/// Both list it in `refused`, so the form comes back with the sentence
/// under the field, and name it beside the other refused fields. A built
/// server once found such text no value of its type only when it decoded
/// the whole record, and answered the sentence in `detail` alone; it now
/// reads each field as its type as it goes
/// (`ffi_bridge/text_reads_as_its_type.rs`), as serve does.
#[test]
fn text_that_is_not_a_value_of_its_exact_type_is_listed_on_both_servers() {
    let (served, built) = (shop(false), shop(true));
    let requests: [(&str, &str, &str, Vec<(String, String)>, &str); 4] = [
        ("an amount typed with a comma", "POST", "price=12%2C50&course=Main&seats=2", pairs([("price", "Write an amount such as 12.50.")]), "`price`: Write an amount such as 12.50."),
        ("an amount left empty", "POST", "price=&course=Main&seats=2", pairs([("price", "Write an amount such as 12.50.")]), "`price`: Write an amount such as 12.50."),
        ("a course the choice does not have", "GET", "price=12.50&course=Soup&seats=2", pairs([("course", "Choose one of Starter, Main, Dessert.")]), "`course`: Choose one of Starter, Main, Dessert."),
        (
            "beside a value a rule refuses",
            "POST",
            "price=12%2C50&course=Soup&seats=0",
            pairs([("price", "Write an amount such as 12.50."), ("course", "Choose one of Starter, Main, Dessert."), ("seats", "Write a number between 1 and 6.")]),
            "`price`: Write an amount such as 12.50. (2 more values were refused.)",
        ),
    ];
    for (what, method, text, entries, detail) in &requests {
        let (path, body) = if *method == "GET" { (format!("/orders?{text}"), String::new()) } else { ("/orders".to_string(), text.to_string()) };
        let from_serve = ask(served.1, method, &path, FORM, &body, &[]);
        assert_eq!((from_serve.0, &said(&from_serve.1), from_serve.1["detail"].as_str()), (400, entries, Some(*detail)), "{what}, from `corvid serve`: {}", from_serve.1);
        let from_build = ask(built.1, method, &path, FORM, &body, &[]);
        assert_eq!(from_serve, from_build, "{what}: the two servers answer alike");
    }
}

/// What `corvid serve` answers for the cases above, held now: the half of
/// [`text_that_is_not_a_value_of_its_exact_type_is_listed_on_both_servers`]
/// that is built.
#[test]
fn text_that_is_not_a_value_of_its_exact_type_is_told_what_to_write() {
    let served = shop(false);
    let (status, refused) = ask(served.1, "POST", "/orders", FORM, "price=12%2C50&course=Soup&seats=0", &[]);
    assert_eq!(status, 400, "{refused}");
    assert_eq!(
        said(&refused),
        pairs([("price", "Write an amount such as 12.50."), ("course", "Choose one of Starter, Main, Dessert."), ("seats", "Write a number between 1 and 6.")]),
        "{refused}"
    );
    assert_eq!(refused["detail"], "`price`: Write an amount such as 12.50. (2 more values were refused.)", "{refused}");
    // The page puts each sentence under its field, and never a type's name.
    let browser = [("Accept".to_string(), "text/html".to_string())];
    let (_, page) = ask(served.1, "POST", "/orders", FORM, "price=12%2C50&course=Main&seats=2", &browser);
    let page = page.as_str().expect("a page");
    assert!(page.contains("<p id=\"corvid-refused-price\" class=\"corvid-refused\">Write an amount such as 12.50.</p>"), "{page}");
    assert!(page.contains("<li><a href=\"#corvid-field-price\">Price: Write an amount such as 12.50.</a></li>"), "{page}");
    assert!(!page.contains("is not Decimal") && !page.contains("Decimal"), "{page}");
}


/// What was expected and what was found are beside the list however a
/// value arrives (readiness 881). A refused JSON body had `expected` and
/// `found` there; the same value refused in a form or a query had
/// neither. Each value here is sent five ways to both servers: a route's
/// form, a route's query, an action's form, a route's JSON body and an
/// action's JSON input. The two servers answer each alike, whole, and
/// every way says the same `expected` and the same `rule`.
///
/// A form's text for a choice was once refused by `struct`, and for an
/// optional number by `Option<Int>`, where JSON said `one of Starter,
/// Main, Dessert`, `Course` and `Int`.
#[test]
fn what_was_expected_and_found_is_said_however_a_value_arrives() {
    let (served, built) = (shop(false), shop(true));
    const MISSING: &str = "no value (the field is missing)";
    // What is refused, the form's text, the JSON, `expected`, `rule`, and
    // what a form or a query is found to hold: the text as it was sent.
    let values: [(&str, &str, serde_json::Value, &str, &str, &str); 7] = [
        ("a built-in rule", "price=12.50&course=Main&seats=0", json!({"price": "12.50", "course": "Main", "seats": 0}), "a number between 1 and 6", "between(1, 6)", "0"),
        ("text for a number", "price=12.50&course=Main&seats=two", json!({"price": "12.50", "course": "Main", "seats": "two"}), "Int", "Int", "two"),
        ("a required field left out", "price=12.50&course=Main", json!({"price": "12.50", "course": "Main"}), "Int", "Int", MISSING),
        ("an amount that is not one", "price=cheap&course=Main&seats=2", json!({"price": "cheap", "course": "Main", "seats": 2}), "Decimal", "Decimal", "cheap"),
        ("an option the choice does not have", "price=12.50&course=Soup&seats=2", json!({"price": "12.50", "course": "Soup", "seats": 2}), "one of Starter, Main, Dessert", "one of Starter, Main, Dessert", "Soup"),
        ("a choice left out", "price=12.50&seats=2", json!({"price": "12.50", "seats": 2}), "Course", "Course", MISSING),
        ("text for an optional number", "price=12.50&course=Main&seats=2&floor=two", json!({"price": "12.50", "course": "Main", "seats": 2, "floor": "two"}), "Int", "Int", "two"),
    ];
    for (what, text, sent, expected, rule, found_as_text) in &values {
        let ways: [(&str, &str, String, &str, String, bool); 5] = [
            ("a route's form", "POST", "/orders".into(), FORM, text.to_string(), true),
            ("a route's query", "GET", format!("/orders?{text}"), FORM, String::new(), true),
            ("an action's form", "POST", "/actions/order".into(), FORM, text.to_string(), true),
            ("a route's JSON body", "POST", "/orders.json".into(), JSON, sent.to_string(), false),
            ("an action's JSON input", "POST", "/actions/order".into(), JSON, sent.to_string(), false),
        ];
        for (way, method, path, content_type, body, as_text) in &ways {
            let from_serve = ask(served.1, method, path, content_type, body, &[]);
            let from_build = ask(built.1, method, path, content_type, body, &[]);
            assert_eq!(from_serve.0, 400, "{what}, {way}: {from_serve:?}");
            assert_eq!(from_serve, from_build, "{what}, {way}: the two servers answer alike");
            let answer = &from_serve.1;
            assert_eq!(answer["expected"], *expected, "{what}, {way}: {answer}");
            assert_eq!((&answer["rule"], &answer["refused"][0]["rule"]), (&json!(rule), &json!(rule)), "{what}, {way}: {answer}");
            assert!(answer["found"].is_string(), "{what}, {way}: {answer}");
            if *as_text {
                assert_eq!(answer["found"], *found_as_text, "{what}, {way}: {answer}");
            }
            // A field left out is found alike in a form and in JSON.
            if *found_as_text == MISSING {
                assert_eq!(answer["found"], MISSING, "{what}, {way}: {answer}");
                assert_eq!(answer["refused"][0]["missing"], true, "{what}, {way}: {answer}");
            }
            // The pair is beside the list alone: an entry has the keys it had.
            let keys: Vec<&str> = answer["refused"][0].as_object().unwrap().keys().map(String::as_str).filter(|key| *key != "value").collect();
            assert_eq!(keys, ["found", "in", "label", "message", "missing", "path", "rule"], "{what}, {way}: {answer}");
        }
    }
}
