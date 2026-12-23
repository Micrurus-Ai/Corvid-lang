//! A refused value is told what to write, in one sentence that is the
//! same for a form, a query and a JSON body: "Write text of 1 to 80
//! characters." It used to depend on how the value arrived ("an empty
//! value is not text of 1 to 80 characters" to a form, "must be text of 1
//! to 80 characters" to a JSON body). Each test starts a real server.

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
    serve_program(DESK)
}

fn serve_program(source: &str) -> Served {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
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
    assert_eq!((status, serve_support::the_part(&page).as_str()), (200, "Ada"), "{page}");

    // The field a person left empty.
    let (status, _, refused) = form("customer=&priority=2", &[]);
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["detail"], "`customer`: Write text of 1 to 80 characters.", "{refused}");
    assert_eq!(refused["refused"][0]["message"], "Write text of 1 to 80 characters.", "{refused}");

    // A browser is shown the same words, as a sentence beside the field,
    // on the form brought back holding what was typed.
    let browser = [("Accept".to_string(), "text/html".to_string())];
    let (status, _, page) = form("customer=&priority=2", &browser);
    assert_eq!(status, 400, "{page}");
    let page = page.as_str().expect("a page");
    // In the list at the top, the label and the sentence; under the field, the sentence alone.
    assert!(page.contains(">Customer: Write text of 1 to 80 characters.</a>"), "{page}");
    assert!(page.contains(">Write text of 1 to 80 characters.</p>"), "{page}");
    assert!(page.contains(r#"name="priority" value="2""#), "{page}");
    assert!(!page.contains("form param") && !page.contains("is not text"), "{page}");

    // Every field that is wrong is named at once, not one per try.
    let (status, _, page) = form("customer=&priority=9", &browser);
    assert_eq!(status, 400, "{page}");
    let page = page.as_str().expect("a page");
    assert!(page.contains("<h1>New ticket: two things to fix</h1>"), "{page}");
    assert!(page.contains(r##"href="#corvid-field-priority""##), "{page}");

    let (_, _, refused) = form("customer=Ada&priority=9", &[]);
    assert_eq!(refused["detail"], "`priority`: Write a number between 1 and 5.", "{refused}");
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
    assert_eq!(refused["detail"], "`tags`: Send a list of at most 2 items.", "{refused}");
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][0]["in"].as_str()), (Some("tags"), Some("query")), "{refused}");
    // A list refused as a whole carries its items.
    assert_eq!(refused["refused"][0]["value"], json!(["a", "b", "c"]), "{refused}");

    // A JSON body names the path, and says the same thing.
    let (status, _, refused) =
        serve_support::request(app.port, "POST", "/tickets.json", &json!({"customer": "", "priority": 2}).to_string(), &[]).expect("the server answers");
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["expected"], "text of 1 to 80 characters", "{refused}");
    assert_eq!(refused["detail"], "`customer`: Write text of 1 to 80 characters.", "{refused}");
    assert_eq!(refused["refused"][0]["message"], "Write text of 1 to 80 characters.", "{refused}");
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][0]["in"].as_str()), (Some("customer"), Some("body")), "{refused}");
    // A JSON body's value is the JSON itself: text is text, a number a number.
    assert_eq!(refused["refused"][0]["value"], "", "{refused}");
    let (_, _, refused) =
        serve_support::request(app.port, "POST", "/tickets.json", &json!({"customer": "Ada", "priority": 9}).to_string(), &[]).expect("the server answers");
    assert_eq!((refused["refused"][0]["path"].as_str(), &refused["refused"][0]["value"]), (Some("priority"), &json!(9)), "{refused}");
    // A field with no `shown as` is named as a form names it, from its name.
    assert_eq!(refused["refused"][0]["label"], "Priority", "{refused}");
}

const RSVP: &str = r#"calc is_saturday(day: String) -> Bool:
    return day == "2027-03-13"

type Rsvp:
    seats: Int shown as "How many seats" where between(1, 6)
    day: String shown as "Which Saturday" where is_saturday else "Write the date as 2027-03-13."
    due_date: String

traces: none

server rsvp:
    route POST "/rsvp" form Rsvp -> html:
        return body.due_date

    route POST "/rsvp.json" body Rsvp -> json String:
        return body.due_date

    route GET "/rsvp" query Rsvp -> json String:
        return query.due_date
"#;

/// Every entry names its field as the form does, in `label`: the field's
/// `shown as`, or the label made from its name. It is the same for a form,
/// a query and a JSON body, for a value of the wrong kind, a value a
/// built-in rule refuses, a value a rule of the program's own refuses, and
/// a field that was not sent.
#[test]
fn a_refused_entry_names_its_field_as_the_form_does() {
    let app = serve_program(RSVP);
    let labels = |refused: &serde_json::Value| -> Vec<(String, String)> {
        let entries = refused["refused"].as_array().unwrap_or_else(|| panic!("a refused list: {refused}"));
        entries.iter().map(|entry| (entry["path"].as_str().unwrap().to_string(), entry["label"].as_str().unwrap_or("no label").to_string())).collect()
    };
    let named = |path: &str, label: &str| (path.to_string(), label.to_string());
    let form = |body: &str| serve_support::request_as(app.port, "POST", "/rsvp", "application/x-www-form-urlencoded", body, &[]).expect("the server answers").2;
    let query = |text: &str| serve_support::request(app.port, "GET", &format!("/rsvp?{text}"), "", &[]).expect("the server answers").2;
    let body = |sent: serde_json::Value| serve_support::request(app.port, "POST", "/rsvp.json", &sent.to_string(), &[]).expect("the server answers").2;

    // A form: a built-in rule, a value of the wrong kind with a field not
    // sent, and a rule of the program's own.
    assert_eq!(labels(&form("seats=9&day=2027-03-13&due_date=x")), [named("seats", "How many seats")]);
    assert_eq!(labels(&form("seats=two&day=2027-03-13")), [named("seats", "How many seats"), named("due_date", "Due date")]);
    assert_eq!(labels(&form("seats=2&day=tomorrow&due_date=x")), [named("day", "Which Saturday")]);
    // A query says the same.
    assert_eq!(labels(&query("seats=9&day=2027-03-13&due_date=x")), [named("seats", "How many seats")]);
    assert_eq!(labels(&query("seats=2&day=tomorrow&due_date=x")), [named("day", "Which Saturday")]);
    // A JSON body: the decoder's refusals and the rule's, in one list.
    let mixed = labels(&body(json!({"seats": 9, "day": "tomorrow", "due_date": 3})));
    for expected in [named("seats", "How many seats"), named("day", "Which Saturday"), named("due_date", "Due date")] {
        assert!(mixed.contains(&expected), "{expected:?} is not among {mixed:?}");
    }
    assert_eq!(labels(&body(json!({"seats": 2, "day": "tomorrow", "due_date": "x"}))), [named("day", "Which Saturday")]);
}

const BOOKING: &str = r#"calc is_saturday(day: String) -> Bool:
    return day == "2027-03-13"

type Booking:
    seats: Int shown as "How many seats" where between(1, 6)
    day: String shown as "Which Saturday" where is_saturday else "Write the date as 2027-03-13."
    price: Decimal
    portions: Int
    code: String where is_saturday

traces: none

server booking:
    route POST "/booking" form Booking -> html:
        return body.day

    route POST "/booking.json" body Booking -> json String:
        return body.day

    route GET "/booking" query Booking -> json String:
        return query.day
"#;

/// One sentence for each refusal, the same for a form, a query and a JSON
/// body, whichever kind of rule refused the value
/// (docs/proposals/one-shape-for-a-refused-input.md, slice 3): what to
/// write, with no field name, no value, no code marks, no type's name and
/// no calc's name. `detail` is the first entry as a program names it, with
/// the count of the rest.
///
/// Two things the first testers met are held here. An amount typed
/// `12,50` was answered "is not Decimal", a type's name (readiness item
/// 233). A whole number sent as `8.0` was "the out-of-range integer 8.0"
/// (item 234).
#[test]
fn every_refusal_says_one_sentence_however_the_value_arrived() {
    let app = serve_program(BOOKING);
    let said = |refused: &serde_json::Value| -> Vec<(String, String)> {
        let entries = refused["refused"].as_array().unwrap_or_else(|| panic!("a refused list: {refused}"));
        let mut said: Vec<(String, String)> = entries.iter().map(|entry| (entry["path"].as_str().unwrap().to_string(), entry["message"].as_str().unwrap().to_string())).collect();
        said.sort();
        said
    };
    let every = [
        ("code", "This value is not accepted."),
        ("day", "Write the date as 2027-03-13."),
        ("portions", "Write a whole number, with no decimal point."),
        ("price", "Write an amount such as 12.50."),
        ("seats", "Write a number between 1 and 6."),
    ]
    .map(|(path, message)| (path.to_string(), message.to_string()));
    let text = "seats=0&day=tomorrow&price=12%2C50&portions=8.0&code=x";
    let form = serve_support::request_as(app.port, "POST", "/booking", "application/x-www-form-urlencoded", text, &[]).expect("the server answers");
    let query = serve_support::request(app.port, "GET", &format!("/booking?{text}"), "", &[]).expect("the server answers");
    let sent = json!({"seats": 0, "day": "tomorrow", "price": "12,50", "portions": 8.0, "code": "x"});
    let body = serve_support::request(app.port, "POST", "/booking.json", &sent.to_string(), &[]).expect("the server answers");
    for (way, (status, _, refused)) in [("a form", &form), ("a query", &query), ("a JSON body", &body)] {
        assert_eq!(*status, 400, "{way}: {refused}");
        assert_eq!(said(refused), every, "{way}: {refused}");
        assert_eq!(refused["detail"], "`seats`: Write a number between 1 and 6. (4 more values were refused.)", "{way}: {refused}");
        // Nothing a person reads names the type, the calc, the field or the value.
        let words = format!("{} {}", refused["detail"], every.iter().map(|(_, message)| message.as_str()).collect::<Vec<_>>().join(" "));
        for hidden in ["Booking", "is_saturday", "Decimal", "Int", "12,50", "tomorrow"] {
            assert!(!words.contains(hidden), "{way}: a person is shown `{hidden}`: {words}");
        }
        // What a program reads is where it was: the rule, the path, the part of the request.
        let seats = refused["refused"].as_array().unwrap().iter().find(|entry| entry["path"] == "seats").unwrap();
        assert_eq!((seats["rule"].as_str(), seats["label"].as_str(), seats["missing"].as_bool()), (Some("between(1, 6)"), Some("How many seats"), Some(false)), "{way}: {refused}");
    }

    // One value refused: `detail` counts nothing more. A field left empty
    // and a field left out are told the same thing.
    let (_, _, one) = serve_support::request_as(app.port, "POST", "/booking", "application/x-www-form-urlencoded", "seats=2&day=2027-03-13&price=&portions=1&code=2027-03-13", &[]).unwrap();
    assert_eq!((one["detail"].as_str(), one["refused"][0]["message"].as_str()), (Some("`price`: Write an amount such as 12.50."), Some("Write an amount such as 12.50.")), "{one}");
    let (_, _, left_out) = serve_support::request_as(app.port, "POST", "/booking", "application/x-www-form-urlencoded", "seats=2&day=2027-03-13&price=1.50&code=2027-03-13", &[]).unwrap();
    assert_eq!((left_out["detail"].as_str(), left_out["refused"][0]["message"].as_str()), (Some("`portions`: Fill this in."), Some("Fill this in.")), "{left_out}");
    let (_, _, json_left_out) = serve_support::request(app.port, "POST", "/booking.json", &json!({"seats": 2, "day": "2027-03-13", "price": "1.50", "code": "2027-03-13"}).to_string(), &[]).unwrap();
    assert_eq!((json_left_out["detail"].as_str(), json_left_out["refused"][0]["message"].as_str()), (Some("`portions`: Fill this in."), Some("Fill this in.")), "{json_left_out}");

    // The page a browser's form gets back: the sentence alone under each
    // field, whose label is drawn above it, and the label with the
    // sentence in the list at the top. One style for both kinds of rule.
    let browser = [("Accept".to_string(), "text/html".to_string())];
    let (status, _, page) = serve_support::request_as(app.port, "POST", "/booking", "application/x-www-form-urlencoded", text, &browser).unwrap();
    assert_eq!(status, 400, "{page}");
    let page = page.as_str().expect("a page");
    assert!(page.contains("five things to fix</h1>"), "{page}");
    for (field, label, sentence) in [
        ("seats", "How many seats", "Write a number between 1 and 6."),
        ("day", "Which Saturday", "Write the date as 2027-03-13."),
        ("price", "Price", "Write an amount such as 12.50."),
        ("portions", "Portions", "Write a whole number, with no decimal point."),
        ("code", "Code", "This value is not accepted."),
    ] {
        assert!(page.contains(&format!("<p id=\"corvid-refused-{field}\" class=\"corvid-refused\">{sentence}</p>")), "under `{field}`: {page}");
        assert!(page.contains(&format!("<li><a href=\"#corvid-field-{field}\">{label}: {sentence}</a></li>")), "in the list, `{field}`: {page}");
    }
    for old in ["is not Decimal", "Which Saturday: Write the date as 2027-03-13.</p>", "is not a number", "must be", "must satisfy", "is_saturday"] {
        assert!(!page.contains(old), "the page still says `{old}`: {page}");
    }
}
