//! A `Decimal` held to `at_most_places(n)` is refused text written with
//! more digits after the point wherever it arrives
//! (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 2): a form,
//! a query, a JSON body, an action's input record and an action's own
//! parameter, each with the same sentence and the same whole entry.
//! Places are counted as written, so `1.500` is refused where `1.50` is
//! kept. Joined to a range, a value that breaks either, or both, is told
//! the one sentence that says both. The form's field carries the pattern
//! that takes exactly what the rule's shape admits.
//!
//! Each test sends the same requests to `corvid serve`, which runs the
//! program on the interpreter, and to the server `corvid build
//! --target=server` builds as native code, and holds both to the same
//! answers. What arrives from outside is read by the decoder both share.
//! An action's own ruled parameter is also checked where the call starts,
//! which native code does not do for this rule yet, so it refuses to build
//! that program: that one case runs on `corvid serve` now and is ignored
//! on both servers until native code checks the rule.

mod serve_support;

use serde_json::{json, Value};
use std::process::{Child, Command};

const INVOICES: &str = r#"type NewInvoice:
    customer: String where len_between(1, 80)
    amount: Decimal where between(0.01, 100000) and at_most_places(2)

type Search:
    under: Decimal where at_most_places(2)

type Count:
    units: Decimal where at_most_places(0)

traces: none

type Tip:
    amount: Decimal where at_most_places(2) and between(0.50, 20.00)

action tip(tip: Tip) -> String requires anyone:
    return "tipped " + tip.amount.to_string()

server invoices:
    route GET "/" -> html:
        return form_for("POST /invoices", "Add")

    route GET "/count" -> html:
        return form_for("POST /counted", "Count")

    route POST "/invoices" form NewInvoice -> html:
        return body.customer + " owes " + body.amount.to_string()

    route POST "/counted" form Count -> html:
        return "counted " + body.units.to_string()

    route POST "/invoices.json" body NewInvoice -> json String:
        return body.customer + " owes " + body.amount.to_string()

    route GET "/find" query Search -> json String:
        return "under " + query.under.to_string()
"#;

/// An action that takes the amount as its own parameter, with the rule
/// written on the parameter.
const CHARGE: &str = r#"traces: none

action charge(amount: Decimal where between(0.50, 20.00) and at_most_places(2), note: String) -> String requires anyone:
    return note + " " + amount.to_string()

action count(units: Decimal where at_most_places(0)) -> String requires anyone:
    return "counted " + units.to_string()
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

const JOINED: &str = "between(0.01, 100000) and at_most_places(2)";
const JOINED_SENTENCE: &str = "Write a number between 0.01 and 100000 with at most 2 decimal places.";

/// How a refused amount was sent, which decides the part of the request
/// its entry names (`in`) and how it shows what it found: a JSON value as
/// JSON, with its quotes, and a form's or a query's text as it was typed.
#[derive(Clone, Copy)]
enum Sent {
    Json,
    Form,
    Query,
}

/// The whole entry for `value`, an amount refused by `rule` at `path`.
fn entry(sent: Sent, path: &str, label: &str, rule: &str, message: &str, value: &str) -> Value {
    json!({
        "path": path,
        "in": if matches!(sent, Sent::Query) { "query" } else { "body" },
        "label": label,
        "rule": rule,
        "message": message,
        "found": if matches!(sent, Sent::Json) { format!("\"{value}\"") } else { value.to_string() },
        "value": value,
        "missing": false,
    })
}

#[test]
fn a_form_refuses_an_amount_with_too_many_places_in_words() {
    for (server, app) in servers(INVOICES) {
        let form = |path: &str, body: &str, headers: &[(String, String)]| {
            serve_support::request_as(app.port, "POST", path, "application/x-www-form-urlencoded", body, headers).expect("the server answers")
        };
        // No places, one and two pass, with the scale kept as typed.
        for inside in ["12", "12.5", "1.50", "0.01", "100000.00"] {
            let (status, _, page) = form("/invoices", &format!("customer=Ada&amount={inside}"), &[]);
            assert_eq!((status, page.as_str()), (200, Some(format!("Ada owes {inside}").as_str())), "{server}: {page}");
        }
        // Too many places in range, the right places out of range, and
        // both: one sentence, and the whole entry.
        for outside in ["1.005", "1.500", "100000.01", "0.001"] {
            let (status, _, refused) = form("/invoices", &format!("customer=Ada&amount={outside}"), &[]);
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(refused["detail"], format!("`amount`: {JOINED_SENTENCE}"), "{server}: {refused}");
            assert_eq!(refused["refused"], json!([entry(Sent::Form, "amount", "Amount", JOINED, JOINED_SENTENCE, outside)]), "{server}: {refused}");
        }
        // With no places allowed, a point is one too many.
        let (status, _, page) = form("/counted", "units=7", &[]);
        assert_eq!((status, page.as_str()), (200, Some("counted 7")), "{server}: {page}");
        let (status, _, refused) = form("/counted", "units=7.0", &[]);
        assert_eq!(status, 400, "{server}: {refused}");
        assert_eq!(refused["refused"], json!([entry(Sent::Form, "units", "Units", "at_most_places(0)", "Write an amount with no decimal places.", "7.0")]), "{server}: {refused}");
        // A browser is shown the sentence beside the field, on the form
        // brought back holding what was typed, its pattern still there.
        let browser = [("Accept".to_string(), "text/html".to_string())];
        let (status, _, page) = form("/invoices", "customer=Ada&amount=1.005", &browser);
        assert_eq!(status, 400, "{server}: {page}");
        let page = page.as_str().expect("a page");
        assert!(page.contains(&format!(">{JOINED_SENTENCE}</p>")), "{server}: {page}");
        assert!(page.contains(r#"pattern="[+\-]?[0-9]+(\.[0-9]{1,2})?""#) && page.contains(r#"name="amount" value="1.005""#), "{server}: {page}");
    }
}

/// The control is exact text whose `pattern` takes no more digits after
/// the point than the rule allows, and no point when it allows none, so
/// the browser stops `1.005` before it is sent. The range is the server's
/// to check: the field carries no `min` or `max`.
#[test]
fn the_forms_control_takes_no_more_places_than_the_rule() {
    for (server, app) in servers(INVOICES) {
        let (status, _, page) = serve_support::request(app.port, "GET", "/", "", &[]).expect("the server answers");
        assert_eq!(status, 200, "{server}: {page}");
        let page = page.as_str().expect("a page");
        assert!(page.contains(r#"<label>Amount<input required inputmode="decimal" pattern="[+\-]?[0-9]+(\.[0-9]{1,2})?" name="amount"></label>"#), "{server}: {page}");
        assert!(!page.contains("min=") && !page.contains("max="), "{server}: {page}");
        let (status, _, page) = serve_support::request(app.port, "GET", "/count", "", &[]).expect("the server answers");
        assert_eq!(status, 200, "{server}: {page}");
        let page = page.as_str().expect("a page");
        assert!(page.contains(r#"<label>Units<input required inputmode="decimal" pattern="[+\-]?[0-9]+" name="units"></label>"#), "{server}: {page}");
    }
}

#[test]
fn a_json_body_and_a_query_refuse_it_with_the_same_entry() {
    for (server, app) in servers(INVOICES) {
        let post = |body: Value| serve_support::request(app.port, "POST", "/invoices.json", &body.to_string(), &[]).expect("the server answers");
        for inside in ["12.5", "1.50", "100000.00"] {
            let (status, _, kept) = post(json!({"customer": "Ada", "amount": inside}));
            assert_eq!((status, kept.as_str()), (200, Some(format!("Ada owes {inside}").as_str())), "{server}: {kept}");
        }
        for outside in ["1.005", "1.500", "100000.01", "0.001"] {
            let (status, _, refused) = post(json!({"customer": "Ada", "amount": outside}));
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(refused["expected"], "a number between 0.01 and 100000 with at most 2 decimal places", "{server}: {refused}");
            assert_eq!(refused["detail"], format!("`amount`: {JOINED_SENTENCE}"), "{server}: {refused}");
            assert_eq!(refused["refused"], json!([entry(Sent::Json, "amount", "Amount", JOINED, JOINED_SENTENCE, outside)]), "{server}: {refused}");
        }
        // Every refused field is named at once.
        let (_, _, both) = post(json!({"customer": "", "amount": "1.005"}));
        let paths: Vec<&str> = both["refused"].as_array().expect("entries").iter().filter_map(|entry| entry["path"].as_str()).collect();
        assert_eq!(paths, ["customer", "amount"], "{server}: {both}");

        let get = |path: &str| serve_support::request(app.port, "GET", path, "", &[]).expect("the server answers");
        let (status, _, found) = get("/find?under=19.90");
        assert_eq!((status, found.as_str()), (200, Some("under 19.90")), "{server}: {found}");
        for outside in ["1.005", "1.500"] {
            let (status, _, refused) = get(&format!("/find?under={outside}"));
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(refused["detail"], "`under`: Write an amount with at most 2 decimal places.", "{server}: {refused}");
            assert_eq!(
                refused["refused"],
                json!([entry(Sent::Query, "under", "Under", "at_most_places(2)", "Write an amount with at most 2 decimal places.", outside)]),
                "{server}: {refused}"
            );
        }
    }
}

/// An action's input record is held the same way, so a person's form and
/// an assistant's call are refused with the rule's sentence, and its
/// schema carries the pattern and the number of places.
#[test]
fn an_actions_input_refuses_it_too() {
    for (server, app) in servers(INVOICES) {
        let call = |body: Value| serve_support::request(app.port, "POST", "/actions/tip", &body.to_string(), &[]).expect("the server answers");
        let (status, _, tipped) = call(json!({"amount": "20.00"}));
        assert_eq!(status, 200, "{server}: {tipped}");
        assert!(tipped.to_string().contains("tipped 20.00"), "{server}: {tipped}");
        for outside in ["1.005", "20.01", "0.001"] {
            let (status, _, refused) = call(json!({"amount": outside}));
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(
                refused["refused"],
                json!([entry(Sent::Json, "amount", "Amount", "between(0.50, 20.00) and at_most_places(2)", "Write a number between 0.50 and 20.00 with at most 2 decimal places.", outside)]),
                "{server}: {refused}"
            );
        }
    }
}

/// The calls to an action whose own parameter carries the rule, and what
/// each is answered: JSON and a form, inside the rule and breaking it.
fn an_actions_own_parameter_is_held(app: &Served, server: &str) {
    const FORM: &str = "application/x-www-form-urlencoded";
    const JSON: &str = "application/json";
    let ask = |action: &str, content_type: &str, body: &str| {
        let (status, _, value) = serve_support::request_as(app.port, "POST", &format!("/actions/{action}"), content_type, body, &[]).expect("the server answers");
        (status, value)
    };
    for (content_type, body) in [(JSON, json!({"amount": "12.5", "note": "x"}).to_string()), (FORM, "amount=20.00&note=x".to_string())] {
        let (status, kept) = ask("charge", content_type, &body);
        assert_eq!(status, 200, "{server}: {kept}");
    }
    let sentence = "Write a number between 0.50 and 20.00 with at most 2 decimal places.";
    for outside in ["1.005", "1.500", "20.01", "0.001"] {
        for (sent, content_type, body) in [(Sent::Json, JSON, json!({"amount": outside, "note": "x"}).to_string()), (Sent::Form, FORM, format!("amount={outside}&note=x"))] {
            let (status, refused) = ask("charge", content_type, &body);
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(refused["detail"], format!("`amount`: {sentence}"), "{server}: {refused}");
            assert_eq!(
                refused["refused"],
                json!([entry(sent, "amount", "Amount", "between(0.50, 20.00) and at_most_places(2)", sentence, outside)]),
                "{server}, {content_type}: {refused}"
            );
        }
    }
    let (status, counted) = ask("count", JSON, &json!({"units": "7"}).to_string());
    assert_eq!(status, 200, "{server}: {counted}");
    let (status, refused) = ask("count", JSON, &json!({"units": "7.0"}).to_string());
    assert_eq!(status, 400, "{server}: {refused}");
    assert_eq!(
        refused["refused"],
        json!([entry(Sent::Json, "units", "Units", "at_most_places(0)", "Write an amount with no decimal places.", "7.0")]),
        "{server}: {refused}"
    );
}

/// A rule on an action's own parameter answers `400` with the entry a
/// record's field gets, never `500`.
#[test]
fn an_actions_own_parameter_is_held_on_corvid_serve() {
    an_actions_own_parameter_is_held(&served(CHARGE), "corvid serve");
}

#[test]
#[ignore = "native code does not check `at_most_places` yet, so the server with a ruled parameter does not build"]
fn an_actions_own_parameter_is_held_on_both_servers() {
    for (server, app) in servers(CHARGE) {
        an_actions_own_parameter_is_held(&app, server);
    }
}
