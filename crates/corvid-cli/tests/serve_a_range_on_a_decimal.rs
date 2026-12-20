//! A `Decimal` held to a range is refused outside it wherever it arrives
//! (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 1): a form,
//! a query, a JSON body and an action's input, each with the same words
//! and the same entry (`rule`, `message`, `value`, `label`, `in`,
//! `missing`). The amount arrives as text and is compared by its digits:
//! `0.01` passes and `0.009` does not. Each test sends the same requests
//! to `corvid serve`, which runs the program on the interpreter, and to
//! the server `corvid build --target=server` builds as native code, and
//! holds both to the same answers.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

const INVOICES: &str = r#"type NewInvoice:
    customer: String where len_between(1, 80)
    amount: Decimal where between(0.01, 100000)

type Search:
    at_least: Decimal where between(0, 100000)

traces: none

type Tip:
    amount: Decimal where between(0.50, 20.00)

action tip(tip: Tip) -> String requires anyone:
    return "tipped " + tip.amount.to_string()

server invoices:
    route GET "/" -> html:
        return form_for("POST /invoices", "Add")

    route POST "/invoices" form NewInvoice -> html:
        return body.customer + " owes " + body.amount.to_string()

    route POST "/invoices.json" body NewInvoice -> json String:
        return body.customer + " owes " + body.amount.to_string()

    route GET "/find" query Search -> json String:
        return "from " + query.at_least.to_string()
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

/// The program under `corvid serve` and as a built server, each named for
/// the message of a test that fails on it.
fn servers() -> [(&'static str, Served); 2] {
    let project = || {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), INVOICES).unwrap();
        dir
    };
    let dir = project();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let served = Served { child, port, _dir: dir };
    let dir = project();
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_support::built_server(dir.path()));
    let built = Served { child, port, _dir: dir };
    [("corvid serve", served), ("the built server", built)]
}

/// The one entry every door gives for an amount outside the range.
fn assert_entry(refused: &serde_json::Value, path: &str, label: &str, sent_in: &str, value: &str) {
    let entry = &refused["refused"][0];
    assert_eq!(
        (entry["path"].as_str(), entry["rule"].as_str(), entry["label"].as_str(), entry["in"].as_str(), entry["missing"].as_bool(), entry["value"].as_str()),
        (Some(path), Some(if path == "at_least" { "between(0, 100000)" } else { "between(0.01, 100000)" }), Some(label), Some(sent_in), Some(false), Some(value)),
        "{refused}"
    );
    assert!(entry["message"].as_str().is_some_and(|message| message.contains("a number between")), "{refused}");
}

#[test]
fn a_form_refuses_an_amount_outside_the_range_in_words() {
    for (server, app) in servers() {
        let form = |body: &str, headers: &[(String, String)]| {
            serve_support::request_as(app.port, "POST", "/invoices", "application/x-www-form-urlencoded", body, headers).expect("the server answers")
        };
        // Each bound passes, with its scale kept.
        for inside in ["0.01", "100000", "100000.00"] {
            let (status, _, page) = form(&format!("customer=Ada&amount={inside}"), &[]);
            assert_eq!((status, page.as_str()), (200, Some(format!("Ada owes {inside}").as_str())), "{server}: {page}");
        }
        // One step past each is refused.
        for outside in ["0.009", "100000.01"] {
            let (status, _, refused) = form(&format!("customer=Ada&amount={outside}"), &[]);
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(refused["detail"], format!("form param `amount`: `{outside}` is not a number between 0.01 and 100000"), "{server}: {refused}");
            assert_entry(&refused, "amount", "Amount", "body", outside);
        }
        // A browser is shown the sentence beside the field, on the form
        // brought back holding what was typed.
        let browser = [("Accept".to_string(), "text/html".to_string())];
        let (status, _, page) = form("customer=Ada&amount=0.009", &browser);
        assert_eq!(status, 400, "{server}: {page}");
        let page = page.as_str().expect("a page");
        assert!(page.contains("is not a number between 0.01 and 100000."), "{server}: {page}");
        assert!(page.contains(r#"name="amount" value="0.009""#), "{server}: {page}");
    }
}

/// The control is exact text: the browser checks the shape of what is
/// typed, and the range is the server's to check, so the field carries
/// no `min` or `max`, which HTML does not apply to a text control.
#[test]
fn the_forms_control_checks_the_shape_and_carries_no_numeric_range() {
    for (server, app) in servers() {
        let (status, _, page) = serve_support::request(app.port, "GET", "/", "", &[]).expect("the server answers");
        assert_eq!(status, 200, "{server}: {page}");
        let page = page.as_str().expect("a page");
        assert!(page.contains(r#"<label>Amount<input required inputmode="decimal" pattern="[+-]?[0-9]+(\.[0-9]+)?" name="amount"></label>"#), "{server}: {page}");
        assert!(!page.contains("min=") && !page.contains("max="), "{server}: {page}");
    }
}

#[test]
fn a_json_body_and_a_query_refuse_it_with_the_same_entry() {
    for (server, app) in servers() {
        let post = |body: serde_json::Value| serve_support::request(app.port, "POST", "/invoices.json", &body.to_string(), &[]).expect("the server answers");
        let (status, _, kept) = post(json!({"customer": "Ada", "amount": "100000.00"}));
        assert_eq!((status, kept.as_str()), (200, Some("Ada owes 100000.00")), "{server}: {kept}");
        for outside in ["0.009", "100000.01"] {
            let (status, _, refused) = post(json!({"customer": "Ada", "amount": outside}));
            assert_eq!(status, 400, "{server}: {refused}");
            assert_eq!(refused["expected"], "a number between 0.01 and 100000", "{server}: {refused}");
            assert_eq!(refused["detail"], format!("at `amount`: expected a number between 0.01 and 100000, found \"{outside}\""), "{server}: {refused}");
            assert_entry(&refused, "amount", "Amount", "body", outside);
        }
        // Every refused field is named at once.
        let (_, _, both) = post(json!({"customer": "", "amount": "0"}));
        let paths: Vec<&str> = both["refused"].as_array().expect("entries").iter().filter_map(|entry| entry["path"].as_str()).collect();
        assert_eq!(paths, ["customer", "amount"], "{server}: {both}");

        let get = |path: &str| serve_support::request(app.port, "GET", path, "", &[]).expect("the server answers");
        let (status, _, found) = get("/find?at_least=100000.00");
        assert_eq!((status, found.as_str()), (200, Some("from 100000.00")), "{server}: {found}");
        let (status, _, refused) = get("/find?at_least=100000.01");
        assert_eq!(status, 400, "{server}: {refused}");
        assert_eq!(refused["detail"], "query param `at_least`: `100000.01` is not a number between 0 and 100000", "{server}: {refused}");
        assert_entry(&refused, "at_least", "At least", "query", "100000.01");
        let (status, _, refused) = get("/find?at_least=-0.01");
        assert_eq!(status, 400, "{server}: {refused}");
    }
}

/// An action's input record is held the same way, so a person's form and
/// an assistant's call are refused with the rule's sentence, each bound
/// shown as it was written.
#[test]
fn an_actions_input_refuses_it_too() {
    for (server, app) in servers() {
        let call = |body: serde_json::Value| serve_support::request(app.port, "POST", "/actions/tip", &body.to_string(), &[]).expect("the server answers");
        let (status, _, tipped) = call(json!({"amount": "20.00"}));
        assert_eq!(status, 200, "{server}: {tipped}");
        assert!(tipped.to_string().contains("tipped 20.00"), "{server}: {tipped}");
        for outside in ["20.01", "0.49"] {
            let (status, _, refused) = call(json!({"amount": outside}));
            assert_eq!(status, 400, "{server}: {refused}");
            let entry = &refused["refused"][0];
            assert_eq!(
                (entry["path"].as_str(), entry["rule"].as_str(), entry["value"].as_str(), entry["label"].as_str(), entry["missing"].as_bool()),
                (Some("amount"), Some("between(0.50, 20.00)"), Some(outside), Some("Amount"), Some(false)),
                "{refused}"
            );
            assert!(entry["message"].as_str().is_some_and(|message| message.contains("a number between 0.50 and 20.00")), "{server}: {refused}");
        }
    }
}
