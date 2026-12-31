//! A request's values are held to the calc rules of their types (calc
//! refinements, slice 2): a JSON body, a form and a query string. A
//! refused value is `400` naming the field, with the rule's message for
//! people, and a browser gets that message on the failure page. Each
//! test starts a real server.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

const SHOP: &str = r#"calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

calc even(n: Int) -> Bool:
    return n % 2 == 0

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    pairs: Int where even

type Basket:
    orders: List<Order>

calc looks_like_a_day(s: String) -> Bool:
    return s.length() == 10 and s.contains("-")

type Booking:
    title: String where not_blank
    day: String where looks_like_a_day else "Write the day as 2026-05-14"
    places: Int where between(1, 20)

traces: none

server shop:
    route POST "/booking" body Booking -> json String:
        return body.day

    route POST "/booking-form" form Booking -> html:
        return body.day

    route POST "/order" body Order -> json String:
        return body.sku

    route POST "/basket" body Basket -> json Int:
        return body.orders.length()

    route POST "/order-form" form Order -> html:
        return body.sku

    route GET "/find" query Order -> json String:
        return query.sku

action place(order: Order) -> String requires anyone:
    return order.sku

action label(sku: String, order: Order) -> String requires anyone:
    return sku + "/" + order.sku

action book(booking: Booking) -> String requires anyone:
    return booking.day

action book_for(guest: String, booking: Booking) -> String requires anyone:
    return guest + "/" + booking.day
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
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, SHOP).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.arg("serve").arg(&src).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

fn header(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

#[test]
fn a_json_body_is_held_to_its_rules() {
    let app = serve();
    let post = |path: &str, body: serde_json::Value| serve_support::request(app.port, "POST", path, &body.to_string(), &[]).expect("the server answers");

    let (status, _, answer) = post("/order", json!({"sku": "SKU-123456", "pairs": 2}));
    assert_eq!((status, &answer), (200, &json!("SKU-123456")));

    // Refused with the field, the rule and the author's message.
    let (status, _, refused) = post("/order", json!({"sku": "sku 1", "pairs": 2}));
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["error"], "invalid_body", "{refused}");
    assert_eq!(refused["field"], "Order.sku", "{refused}");
    assert_eq!(refused["rule"], "valid_sku", "{refused}");
    assert_eq!(refused["message"], "Use the format SKU-123456", "{refused}");
    // The detail is the field as it was sent, then the author's words:
    // no place in the source, no type's name, no calc's name and no value.
    assert_eq!(refused["detail"], "`sku`: Use the format SKU-123456", "{refused}");

    // A rule with no message says the value is not accepted. The calc is
    // named in `rule`, for a developer, and never in the words.
    let (status, _, refused) = post("/order", json!({"sku": "SKU-123456", "pairs": 3}));
    assert_eq!((status, refused["field"].as_str()), (400, Some("Order.pairs")), "{refused}");
    assert_eq!(refused["message"], "This value is not accepted.", "the first entry's sentence: {refused}");
    assert_eq!((refused["detail"].as_str(), refused["rule"].as_str()), (Some("`pairs`: This value is not accepted."), Some("even")), "{refused}");

    // A record inside a list is held too.
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    let (status, _, answer) = post("/basket", json!({"orders": [good, good]}));
    assert_eq!((status, &answer), (200, &json!(2)));
    let (status, _, refused) = post("/basket", json!({"orders": [good, {"sku": "nope", "pairs": 2}]}));
    assert_eq!((status, refused["field"].as_str()), (400, Some("Order.sku")), "{refused}");

    // A body of the wrong shape is still the decoder's own answer.
    let (status, _, shape) = post("/order", json!({"sku": 7, "pairs": 2}));
    assert_eq!((status, shape["error"].as_str()), (400, Some("invalid_body")), "{shape}");
    assert!(shape.get("field").is_none() && shape["expected"].is_string(), "{shape}");
}

#[test]
fn a_form_and_a_query_are_held_to_their_rules() {
    let app = serve();
    let form = |body: &str, headers: &[(String, String)]| {
        serve_support::request_as(app.port, "POST", "/order-form", "application/x-www-form-urlencoded", body, headers).expect("the server answers")
    };
    let (status, _, page) = form("sku=SKU-123456&pairs=2", &[]);
    assert_eq!((status, serve_support::the_part(&page).as_str()), (200, "SKU-123456"), "{page}");

    let (status, _, refused) = form("sku=bad&pairs=2", &[]);
    assert_eq!((status, refused["error"].as_str(), refused["message"].as_str()), (400, Some("invalid_form"), Some("Use the format SKU-123456")), "{refused}");

    // A person's browser is shown the rule's message on the failure page.
    let (status, _, page) = form("sku=bad&pairs=2", &[header("Accept", "text/html,application/xhtml+xml"), header("Referer", "http://localhost/new")]);
    assert_eq!(status, 400, "{page}");
    let page = page.as_str().expect("a page");
    assert!(page.contains("Use the format SKU-123456") && page.contains("<a href=\"/new\">Back</a>"), "{page}");

    let get = |path: &str| serve_support::request(app.port, "GET", path, "", &[]).expect("the server answers");
    let (status, _, answer) = get("/find?sku=SKU-123456&pairs=4");
    assert_eq!((status, &answer), (200, &json!("SKU-123456")));
    let (status, _, refused) = get("/find?sku=SKU-123456&pairs=5");
    assert_eq!((status, refused["error"].as_str(), refused["field"].as_str()), (400, Some("invalid_query"), Some("Order.pairs")), "{refused}");
}

/// An action's input is held the same way, whether it is the action's
/// one record or one of several parameters: the HTTP endpoint, a form,
/// and `corvid act` all read it through one function.
#[test]
fn an_actions_input_is_held_to_its_rules() {
    let app = serve();
    let call = |action: &str, body: serde_json::Value| {
        serve_support::request(app.port, "POST", &format!("/actions/{action}"), &body.to_string(), &[]).expect("the server answers")
    };
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    let (status, _, answer) = call("place", good.clone());
    assert_eq!((status, &answer), (200, &json!("SKU-123456")), "{answer}");

    let (status, _, refused) = call("place", json!({"sku": "bad", "pairs": 2}));
    assert_eq!(status, 400, "{refused}");
    assert_eq!((refused["error"].as_str(), refused["field"].as_str(), refused["rule"].as_str()), (Some("invalid_input"), Some("Order.sku"), Some("valid_sku")), "{refused}");
    assert_eq!(refused["message"], "Use the format SKU-123456", "{refused}");
    // The field as it was sent, then the words: no place in the source, no type, no calc.
    assert_eq!(refused["detail"], "`sku`: Use the format SKU-123456", "{refused}");

    // One of several parameters.
    let (status, _, answer) = call("label", json!({"sku": "A", "order": good}));
    assert_eq!((status, &answer), (200, &json!("A/SKU-123456")), "{answer}");
    let (status, _, refused) = call("label", json!({"sku": "A", "order": {"sku": "SKU-123456", "pairs": 7}}));
    assert_eq!((status, refused["field"].as_str()), (400, Some("Order.pairs")), "{refused}");

    // A form posted to the action.
    let form = |body: &str| serve_support::request_as(app.port, "POST", "/actions/place", "application/x-www-form-urlencoded", body, &[]).expect("the server answers");
    let (status, _, answer) = form("sku=SKU-123456&pairs=2");
    assert_eq!(status, 200, "{answer}");
    let (status, _, refused) = form("sku=bad&pairs=2");
    assert_eq!(status, 400, "{refused}");
    assert!(refused["detail"].as_str().is_some_and(|detail| detail.contains("Use the format SKU-123456")), "{refused}");
    assert!(!refused.to_string().contains("[0..0]"), "{refused}");
    // A form's refusal carries what a JSON refusal carries, so a page can
    // show the author's message alone.
    assert_eq!((refused["error"].as_str(), refused["field"].as_str(), refused["rule"].as_str()), (Some("invalid_form"), Some("Order.sku"), Some("valid_sku")), "{refused}");
    assert_eq!(refused["message"], "Use the format SKU-123456", "{refused}");

    // A person's browser is shown the author's sentence, and nothing a
    // person cannot read: no type name, no rule name, no source name.
    let page = serve_support::request_as(
        app.port,
        "POST",
        "/actions/place",
        "application/x-www-form-urlencoded",
        "sku=bad&pairs=2",
        &[("Accept".to_string(), "text/html".to_string())],
    )
    .expect("the server answers");
    let html = page.2.as_str().unwrap_or_default().to_string();
    assert_eq!(page.0, 400, "{html}");
    assert!(html.contains("<h1>Place: one thing to fix</h1>"), "{html}");
    // The form comes back with the sentence under the field it is about.
    assert!(html.contains(r#"<p id="corvid-refused-sku" class="corvid-refused">Use the format SKU-123456</p>"#), "{html}");
    assert!(html.contains(r#"name="sku" value="bad""#) && html.contains(r#"name="pairs" value="2""#), "{html}");
    for hidden in ["Order.sku", "valid_sku", "[0..0]"] {
        assert!(!html.contains(hidden), "a person is shown `{hidden}`: {html}");
    }
}

/// Every value a rule refuses is in `refused`, in the shape a value its
/// type refused is listed in, each where it sits in what was sent: one
/// shape for a program to read, whichever rule refused the value, and a
/// form whose every refused field is marked at once.
#[test]
fn every_value_a_rule_refuses_is_listed_where_it_was_sent() {
    let app = serve();
    let post = |path: &str, body: serde_json::Value| serve_support::request(app.port, "POST", path, &body.to_string(), &[]).expect("the server answers");
    let listed = |refused: &serde_json::Value| -> Vec<(String, String)> {
        refused["refused"]
            .as_array()
            .unwrap_or_else(|| panic!("no `refused` list: {refused}"))
            .iter()
            .map(|entry| (entry["path"].as_str().unwrap_or("").to_string(), entry["message"].as_str().unwrap_or("").to_string()))
            .collect()
    };
    let pair = |path: &str, message: &str| (path.to_string(), message.to_string());

    // A route's body: both fields, by where they were sent.
    let (status, _, refused) = post("/order", json!({"sku": "bad", "pairs": 3}));
    assert_eq!(status, 400, "{refused}");
    assert_eq!(listed(&refused), [pair("sku", "Use the format SKU-123456"), pair("pairs", "This value is not accepted.")], "{refused}");
    let entry = &refused["refused"][0];
    assert_eq!((entry["found"].as_str(), entry["rule"].as_str()), (Some("\"bad\""), Some("valid_sku")), "{refused}");
    // What was read before is still there, about the first.
    assert_eq!((refused["field"].as_str(), refused["message"].as_str()), (Some("Order.sku"), Some("Use the format SKU-123456")), "{refused}");

    // Inside a list: by position, never by the type's name.
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    let (_, _, refused) = post("/basket", json!({"orders": [good, {"sku": "nope", "pairs": 2}]}));
    assert_eq!(listed(&refused), [pair("orders[1].sku", "Use the format SKU-123456")], "{refused}");

    // An action's parameter is named as it was sent.
    let (_, _, refused) = post("/actions/label", json!({"sku": "A", "order": {"sku": "SKU-123456", "pairs": 7}}));
    assert_eq!(listed(&refused), [pair("order.pairs", "This value is not accepted.")], "{refused}");

    // A form posted by a person comes back with both fields marked.
    let (status, _, page) = serve_support::request_as(
        app.port,
        "POST",
        "/actions/place",
        "application/x-www-form-urlencoded",
        "sku=bad&pairs=3",
        &[("Accept".to_string(), "text/html".to_string())],
    )
    .expect("the server answers");
    let html = page.as_str().unwrap_or_default();
    assert_eq!(status, 400, "{html}");
    assert!(html.contains("<h1>Place: two things to fix</h1>"), "{html}");
    assert!(html.contains(r#"<p id="corvid-refused-sku" class="corvid-refused">Use the format SKU-123456</p>"#), "{html}");
    assert!(html.contains(r#"id="corvid-refused-pairs""#), "{html}");
    assert!(html.contains(r#"name="sku" value="bad""#) && html.contains(r#"name="pairs" value="3""#), "{html}");
}

/// `corvid act` holds the input before it runs the action.
#[test]
fn corvid_act_refuses_an_input_a_rule_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, SHOP).unwrap();
    let act = |input: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir.path()).args(["act", "--file", "main.cor", "place", "--json", input]).output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let (ok, said) = act(r#"{"sku": "SKU-123456", "pairs": 2}"#);
    assert!(ok && said.contains("SKU-123456"), "{said}");
    let (ok, said) = act(r#"{"sku": "bad", "pairs": 2}"#);
    // One line: the value as it was sent, then the author's words. No
    // place in the source, no type's name and no calc's name.
    assert!(!ok, "{said}");
    assert_eq!(said.trim(), "error: `sku`: Use the format SKU-123456", "{said}");
}

/// Every refused field of a request is named in one answer, in one shape,
/// whichever rule refused it, and the keys the answer had before still
/// describe the first (readiness 166 and 168).
#[test]
fn every_refused_field_is_named_in_one_answer() {
    let app = serve();
    // A route's body: two fields of the wrong kind and one missing.
    let (status, _, refused) = serve_support::request(app.port, "POST", "/order", &json!({ "sku": 7 }).to_string(), &[]).expect("the server answers");
    assert_eq!(status, 400, "{refused}");
    assert_eq!((refused["error"].as_str(), refused["path"].as_str()), (Some("invalid_body"), Some("sku")), "the first, as before: {refused}");
    let paths: Vec<&str> = refused["refused"].as_array().expect("a refused list").iter().filter_map(|entry| entry["path"].as_str()).collect();
    assert_eq!(paths, ["sku", "pairs"], "{refused}");
    for entry in refused["refused"].as_array().unwrap() {
        for key in ["path", "message", "found", "rule"] {
            assert!(entry.get(key).is_some(), "every entry has `{key}`: {entry}");
        }
    }
    assert_eq!(refused["refused"][1]["message"], "Fill this in.", "{refused}");

    // An action's parameters: each refused one, its path under its name.
    let (status, _, refused) = serve_support::request(app.port, "POST", "/actions/label", &json!({ "sku": 3, "order": { "sku": "SKU-123456", "pairs": "two" } }).to_string(), &[]).expect("the server answers");
    assert_eq!(status, 400, "{refused}");
    let paths: Vec<&str> = refused["refused"].as_array().expect("a refused list").iter().filter_map(|entry| entry["path"].as_str()).collect();
    assert_eq!(paths, ["sku", "order.pairs"], "{refused}");
    assert_eq!(refused["parameter"], "sku", "the first parameter, as before: {refused}");
}

/// A value a rule of the program's own refuses is listed even when a
/// built-in rule refuses another value in the same request: a JSON body, a
/// form, and an action's input sent either way. The list used to leave it
/// out, so a person fixed two fields, sent the form again and was then
/// told about the third.
#[test]
fn a_value_a_rule_of_the_programs_own_refuses_is_listed_beside_the_others() {
    let app = serve();
    let json_to = |path: &str, body: serde_json::Value| serve_support::request(app.port, "POST", path, &body.to_string(), &[]).expect("the server answers");
    let form_to = |path: &str, body: &str| serve_support::request_as(app.port, "POST", path, "application/x-www-form-urlencoded", body, &[]).expect("the server answers");
    let listed = |refused: &serde_json::Value| -> Vec<(String, String)> {
        refused["refused"]
            .as_array()
            .unwrap_or_else(|| panic!("no `refused` list: {refused}"))
            .iter()
            .map(|entry| (entry["path"].as_str().unwrap_or("").to_string(), entry["rule"].as_str().unwrap_or("").to_string()))
            .collect()
    };
    let pair = |path: &str, rule: &str| (path.to_string(), rule.to_string());
    let all_three = [pair("title", "not_blank"), pair("day", "looks_like_a_day"), pair("places", "between(1, 20)")];
    let sent = json!({"title": "   ", "day": "14 May", "places": 0});
    let sent_as_a_form = "title=+++&day=14+May&places=0";

    // A route's JSON body. The answer's own keys still describe the first.
    let (status, _, refused) = json_to("/booking", sent.clone());
    assert_eq!((status, refused["error"].as_str(), refused["path"].as_str()), (400, Some("invalid_body"), Some("title")), "{refused}");
    assert_eq!(listed(&refused), all_three, "{refused}");
    let day = &refused["refused"][1];
    assert_eq!((day["message"].as_str(), day["found"].as_str()), (Some("Write the day as 2026-05-14"), Some("\"14 May\"")), "{refused}");
    assert!(refused.get("field").is_none(), "the first refusal is the decoder's, as before: {refused}");

    // A route's form.
    let (status, _, refused) = form_to("/booking-form", sent_as_a_form);
    assert_eq!((status, refused["error"].as_str()), (400, Some("invalid_form")), "{refused}");
    assert_eq!(listed(&refused), all_three, "{refused}");
    assert_eq!(refused["refused"][1]["message"], "Write the day as 2026-05-14", "{refused}");

    // An action's input: its one record as JSON and as a form, and a
    // record beside another parameter, each named under its parameter.
    let (status, _, refused) = json_to("/actions/book", sent.clone());
    assert_eq!(status, 400, "{refused}");
    assert_eq!(listed(&refused), all_three, "{refused}");
    let (status, _, refused) = form_to("/actions/book", sent_as_a_form);
    assert_eq!((status, refused["error"].as_str()), (400, Some("invalid_form")), "{refused}");
    assert_eq!(listed(&refused), all_three, "{refused}");
    let (status, _, refused) = json_to("/actions/book_for", json!({"guest": 3, "booking": sent}));
    assert_eq!((status, refused["parameter"].as_str()), (400, Some("guest")), "{refused}");
    assert_eq!(
        listed(&refused),
        [pair("guest", "String"), pair("booking.title", "not_blank"), pair("booking.day", "looks_like_a_day"), pair("booking.places", "between(1, 20)")],
        "{refused}"
    );

    // A value of the wrong kind never decoded, so its own rule is not run
    // on it: it is listed once, as what the decoder refused.
    let (_, _, refused) = json_to("/booking", json!({"title": "   ", "day": 14, "places": 3}));
    assert_eq!(listed(&refused), [pair("title", "not_blank"), pair("day", "String")], "{refused}");

    // A value its rule accepts is not listed, and nothing is refused twice.
    let (_, _, refused) = json_to("/booking", json!({"title": "Tea", "day": "2026-05-14", "places": 0}));
    assert_eq!(listed(&refused), [pair("places", "between(1, 20)")], "{refused}");
}

/// The keys outside the `refused` list describe its first entry, whichever
/// kind of rule refused it. When a rule of the program's own refused the
/// first value sent and the decoder a later one, they used to describe the
/// later one: `detail` was about `pairs` while `refused[0]` was `sku`.
#[test]
fn the_keys_outside_the_list_describe_the_first_refused_value_when_a_rule_of_the_programs_own_refused_it() {
    let app = serve();
    let json_to = |path: &str, body: serde_json::Value| serve_support::request(app.port, "POST", path, &body.to_string(), &[]).expect("the server answers");
    let form_to = |path: &str, body: &str| serve_support::request_as(app.port, "POST", path, "application/x-www-form-urlencoded", body, &[]).expect("the server answers");
    let record = json!({"sku": "nope", "pairs": "two"});
    let answers = [
        ("a route's JSON body", "invalid_body", "sku", json_to("/order", record.clone())),
        ("a route's form", "invalid_form", "sku", form_to("/order-form", "sku=nope&pairs=two")),
        ("a route's query", "invalid_query", "sku", serve_support::request(app.port, "GET", "/find?sku=nope&pairs=two", "", &[]).expect("the server answers")),
        // `error` is the decoder's, kept: one record that is an action's
        // whole input is answered `invalid_body` when it does not decode.
        ("an action's JSON input", "invalid_body", "sku", json_to("/actions/place", record.clone())),
        ("an action's form", "invalid_form", "sku", form_to("/actions/place", "sku=nope&pairs=two")),
        ("an action's several parameters", "invalid_input", "order.sku", json_to("/actions/label", json!({"sku": "x", "order": record}))),
    ];
    for (sent_as, error, first_path, (status, _, refused)) in answers {
        assert_eq!((status, refused["error"].as_str()), (400, Some(error)), "{sent_as}: {refused}");
        let first = &refused["refused"][0];
        assert_eq!((first["path"].as_str(), first["rule"].as_str()), (Some(first_path), Some("valid_sku")), "{sent_as}: {refused}");
        assert_eq!(refused["refused"].as_array().map(Vec::len), Some(2), "{sent_as}: {refused}");
        // What the rule's refusal alone answers, and nothing of the later value.
        assert_eq!(
            (refused["field"].as_str(), refused["rule"].as_str(), refused["message"].as_str()),
            (Some("Order.sku"), Some("valid_sku"), Some("Use the format SKU-123456")),
            "{sent_as}: {refused}"
        );
        // `detail` is that first entry as a program names it, by where it
        // was sent and never by the type that declares it, with the count
        // of the rest: the same line however the values arrived.
        assert_eq!(refused["detail"], format!("`{first_path}`: Use the format SKU-123456 (1 more value was refused.)"), "{sent_as}: {refused}");
        assert_eq!(refused["path"], first_path, "{sent_as}: `path` is the first entry's: {refused}");
        for key in ["expected", "found", "parameter"] {
            assert!(refused.get(key).is_none(), "{sent_as}: `{key}` would describe the second entry: {refused}");
        }
    }

    // The same keys as the rule's refusal gets when it is the only one.
    let (_, _, alone) = json_to("/order", json!({"sku": "nope", "pairs": 2}));
    let (_, _, mixed) = json_to("/order", json!({"sku": "nope", "pairs": "two"}));
    for key in ["error", "field", "rule", "message"] {
        assert_eq!(mixed[key], alone[key], "`{key}`: {mixed} beside {alone}");
    }
    // `detail` is the same first entry, and counts the value refused beside it.
    assert_eq!((alone["detail"].as_str(), mixed["detail"].as_str()), (Some("`sku`: Use the format SKU-123456"), Some("`sku`: Use the format SKU-123456 (1 more value was refused.)")), "{mixed} beside {alone}");

    // The decoder's refusal first: its own keys, as before.
    let (_, _, refused) = json_to("/actions/label", json!({"sku": 5, "order": {"sku": "nope", "pairs": 2}}));
    assert_eq!((refused["parameter"].as_str(), refused["refused"][0]["path"].as_str(), refused["refused"][1]["path"].as_str()), (Some("sku"), Some("sku"), Some("order.sku")), "{refused}");
    assert!(refused.get("field").is_none(), "{refused}");
    let (_, _, refused) = form_to("/booking-form", "title=+++&day=14+May&places=0");
    assert_eq!((refused["refused"][0]["path"].as_str(), refused["refused"][1]["rule"].as_str()), (Some("title"), Some("looks_like_a_day")), "{refused}");
    assert!(refused.get("field").is_none() && refused["detail"].as_str().is_some_and(|detail| detail.contains("title")), "{refused}");
}

/// A form and a query name every refused field too, in the same shape as
/// a JSON body's.
#[test]
fn a_form_and_a_query_name_every_refused_field() {
    let app = serve();
    let form = serve_support::request_as(app.port, "POST", "/order-form", "application/x-www-form-urlencoded", "sku=bad&pairs=many", &[]).expect("the server answers");
    let (status, refused) = (form.0, form.2);
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["error"], "invalid_form", "{refused}");
    let paths: Vec<&str> = refused["refused"].as_array().expect("a refused list").iter().filter_map(|entry| entry["path"].as_str()).collect();
    assert_eq!(paths, ["sku", "pairs"], "the value the calc rule on `sku` refuses is named beside the one the text refuses: {refused}");
    assert_eq!(refused["detail"], "`sku`: Use the format SKU-123456 (1 more value was refused.)", "the detail is about the first of the list: {refused}");
    assert_eq!(refused["refused"][0]["message"], "Use the format SKU-123456", "{refused}");
    for entry in refused["refused"].as_array().unwrap() {
        for key in ["path", "message", "found", "rule"] {
            assert!(entry.get(key).is_some(), "every entry has `{key}`: {entry}");
        }
    }

    // A query missing a field and giving another of the wrong kind.
    let (status, _, refused) = serve_support::request(app.port, "GET", "/find?pairs=x", "", &[]).expect("the server answers");
    assert_eq!(status, 400, "{refused}");
    let entries = refused["refused"].as_array().expect("a refused list");
    let paths: Vec<&str> = entries.iter().filter_map(|entry| entry["path"].as_str()).collect();
    assert_eq!(paths, ["sku", "pairs"], "{refused}");
    assert_eq!((entries[0]["message"].as_str(), entries[0]["found"].as_str()), (Some("Fill this in."), Some("nothing")), "{refused}");
    assert_eq!(entries[1]["found"], "x", "{refused}");
}
