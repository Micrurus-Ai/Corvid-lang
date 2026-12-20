//! A built-in rule with its author's words, `else "..."`, is told in them
//! by both servers (readiness item 62a): an entry's `message` in a refused
//! JSON body, form, query and action input, `detail`, and the sentence under
//! the field and in the list at the top of a form sent back to a browser.
//! The entry's `rule` still names the rule. Each request goes to `corvid
//! serve` and to a built server, and the two answers are compared whole.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

const SHOP: &str = r#"type NewOrder:
    quantity: Int where between(1, 99) else "Order between 1 and 99"
    name: String shown as "Your name" where len_between(1, 40) and not_blank else "Give your name"
    total: Decimal where between(0.01, 1000) and at_most_places(2) else "Write a total up to 1000, to the cent"
    seats: Int where between(1, 6)

action order(new: NewOrder) -> String requires anyone:
    return new.name

action tip(copies: Int where between(1, 9) else "Tip 1 to 9 copies", note: String) -> String requires anyone:
    return note

traces: none

server shop:
    route POST "/orders" form NewOrder -> html:
        return body.name

    route POST "/orders.json" body NewOrder -> json String:
        return body.name

    route GET "/price" query NewOrder -> json String:
        return query.name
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

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), SHOP).unwrap();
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

fn ask(port: u16, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> (u16, serde_json::Value) {
    let (status, _, value) = serve_support::request_as(port, method, path, content_type, body, headers).expect("the server answers");
    (status, value)
}

/// Each refused value's path, rule and sentence, in the order of the list.
fn said(refused: &serde_json::Value) -> Vec<(String, String, String)> {
    let entries = refused["refused"].as_array().unwrap_or_else(|| panic!("a refused list: {refused}"));
    entries
        .iter()
        .map(|entry| (entry["path"].as_str().unwrap().to_string(), entry["rule"].as_str().unwrap_or_default().to_string(), entry["message"].as_str().unwrap().to_string()))
        .collect()
}

fn entries<const N: usize>(entries: [(&str, &str, &str); N]) -> Vec<(String, String, String)> {
    entries.iter().map(|(path, rule, message)| (path.to_string(), rule.to_string(), message.to_string())).collect()
}

#[test]
fn a_built_in_rule_says_the_authors_words_on_both_servers() {
    let (served, built) = (served(), built());
    let text = "quantity=100&name=+&total=1.005&seats=0";
    let sent = json!({"quantity": 100, "name": " ", "total": "1.005", "seats": 0});
    let every = entries([
        ("quantity", "between(1, 99)", "Order between 1 and 99"),
        ("name", "len_between(1, 40) and not_blank", "Give your name"),
        ("total", "between(0.01, 1000) and at_most_places(2)", "Write a total up to 1000, to the cent"),
        // A rule with no words keeps its own sentence.
        ("seats", "between(1, 6)", "Write a number between 1 and 6."),
    ]);
    let every_detail = "`quantity`: Order between 1 and 99 (3 more values were refused.)";
    let tip = entries([("copies", "between(1, 9)", "Tip 1 to 9 copies")]);
    let requests: Vec<(&str, &str, String, &str, String, Vec<(String, String, String)>, &str)> = vec![
        ("a route's form", "POST", "/orders".into(), FORM, text.into(), every.clone(), every_detail),
        ("a route's query", "GET", format!("/price?{text}"), FORM, String::new(), every.clone(), every_detail),
        ("a route's JSON body", "POST", "/orders.json".into(), JSON, sent.to_string(), every.clone(), every_detail),
        ("an action's form", "POST", "/actions/order".into(), FORM, text.into(), every.clone(), every_detail),
        ("an action's JSON input", "POST", "/actions/order".into(), JSON, sent.to_string(), every.clone(), every_detail),
        ("an action's ruled parameter, in JSON", "POST", "/actions/tip".into(), JSON, json!({"copies": 30, "note": "x"}).to_string(), tip.clone(), "`copies`: Tip 1 to 9 copies"),
        ("an action's ruled parameter, in a form", "POST", "/actions/tip".into(), FORM, "copies=30&note=x".into(), tip.clone(), "`copies`: Tip 1 to 9 copies"),
    ];
    for (what, method, path, content_type, body, entries, detail) in &requests {
        let from_serve = ask(served.1, method, path, content_type, body, &[]);
        let from_build = ask(built.1, method, path, content_type, body, &[]);
        assert_eq!(from_serve.0, 400, "{what}: {from_serve:?}");
        assert_eq!(&said(&from_serve.1), entries, "{what}, from `corvid serve`: {}", from_serve.1);
        assert_eq!(from_serve.1["detail"], *detail, "{what}: {}", from_serve.1);
        assert_eq!(from_serve, from_build, "{what}: the two servers answer alike");
    }

    // A value inside every rule is taken.
    let fine = ask(served.1, "POST", "/orders.json", JSON, &json!({"quantity": 5, "name": "Ana", "total": "12.50", "seats": 2}).to_string(), &[]);
    assert_eq!(fine, (200, json!("Ana")));
    assert_eq!(ask(built.1, "POST", "/orders.json", JSON, &json!({"quantity": 5, "name": "Ana", "total": "12.50", "seats": 2}).to_string(), &[]), fine);

    // The page a browser's form gets back: the author's words alone under
    // each field, and with the label in front in the list at the top.
    let browser = [("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/".to_string())];
    for path in ["/orders", "/actions/order"] {
        let from_serve = ask(served.1, "POST", path, FORM, text, &browser);
        let from_build = ask(built.1, "POST", path, FORM, text, &browser);
        assert_eq!(from_serve.0, 400, "{path}: {from_serve:?}");
        assert_eq!(from_serve, from_build, "{path}: the two servers draw the same page");
        let page = from_build.1.as_str().unwrap_or_else(|| panic!("{path}: a page, not {}", from_build.1));
        for (field, label, sentence) in [
            ("quantity", "Quantity", "Order between 1 and 99"),
            ("name", "Your name", "Give your name"),
            ("total", "Total", "Write a total up to 1000, to the cent"),
            ("seats", "Seats", "Write a number between 1 and 6."),
        ] {
            assert!(page.contains(&format!("<p id=\"corvid-refused-{field}\" class=\"corvid-refused\">{sentence}</p>")), "{path}: under `{field}`: {page}");
            assert!(page.contains(&format!("<li><a href=\"#corvid-field-{field}\">{label}: {sentence}</a></li>")), "{path}: in the list, `{field}`: {page}");
        }
        for old in ["Write a number between 1 and 99", "Write text of 1 to 40", "decimal places"] {
            assert!(!page.contains(old), "{path}: the page still says `{old}`: {page}");
        }
    }
}
