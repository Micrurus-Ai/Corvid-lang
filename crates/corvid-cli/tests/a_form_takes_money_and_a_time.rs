//! A form takes money and a moment (`docs/launch/breadth-test.md`,
//! findings 1 and 10).
//!
//! A record with a `Decimal` or an `Instant` field has a form: each is a
//! text control holding the value's exact text, which the server reads
//! with the type's own parser. These tests serve a program and use it
//! over HTTP: the blank form and the filled one draw the controls, what
//! a person types arrives as the typed value with nothing rounded, and
//! text that is not a number or a time is refused with the field named.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

const PAYMENTS: &str = r#"type Payment:
    what: String
    amount: Decimal
    due: Instant

agent filled(amount: Decimal, due: Instant) -> String:
    return form_for("POST /pay", Payment("Rent", amount, due), "Pay")

agent with_time(amount: Decimal) -> String:
    return match "2026-02-01T08:00:00Z".parse_instant():
        Ok(due) -> filled(amount, due)
        Err(why) -> "not a time"

agent edit() -> String:
    return match "950.00".parse_decimal():
        Ok(amount) -> with_time(amount)
        Err(why) -> "not an amount"

traces: none

server pay:
    route GET "/" -> html:
        return form_for("POST /pay", "Pay")

    route GET "/edit" -> html:
        return edit()

    route POST "/pay" form Payment -> html:
        return body.what + ": twice is " + (body.amount + body.amount).to_string() + ", due in " + body.due.in_zone("UTC").year().to_string()
"#;

struct Served {
    child: std::process::Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn served() -> Served {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "corvid.toml", "name = \"pay\"\nversion = \"0.1.0\"\n");
    write(dir.path(), "src/main.cor", PAYMENTS);
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir.path()).args(["serve", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn text(page: serde_json::Value) -> String {
    page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string())
}

fn get(port: u16, path: &str) -> String {
    let (status, _, page) = serve_support::request(port, "GET", path, "", &[]).expect("the request completes");
    assert_eq!(status, 200, "GET {path}: {page}");
    text(page)
}

fn pay(port: u16, body: &str) -> (u16, String) {
    let (status, _, page) =
        serve_support::request_as(port, "POST", "/pay", "application/x-www-form-urlencoded", body, &[]).expect("the request completes");
    (status, text(page))
}

#[test]
fn the_blank_form_and_the_filled_one_draw_a_control_for_each() {
    let app = served();
    let blank = get(app.port, "/");
    let filled = get(app.port, "/edit");

    assert!(blank.contains(r#"<label>Amount<input required inputmode="decimal" pattern="[+\-]?[0-9]+(\.[0-9]+)?" data-corvid-unreadable="Write an amount such as 12.50." name="amount"></label>"#), "{blank}");
    assert!(blank.contains(r#"<label>Due<input required placeholder="2026-01-31T09:30:00Z" data-corvid-unreadable="Write a date and time such as 2026-07-11T08:30:00Z." name="due"></label>"#), "{blank}");
    // The filled form holds each value's exact text: the cents are kept.
    assert!(filled.contains(r#"name="amount" value="950.00">"#), "{filled}");
    assert!(filled.contains(r#"name="due" value="2026-02-01T08:00:00Z">"#), "{filled}");
}

#[test]
fn what_is_typed_arrives_as_money_and_a_moment() {
    let app = served();
    let paid = pay(app.port, "what=Rent&amount=12.50&due=2026-02-01T08%3A00%3A00Z");
    assert_eq!(paid.0, 200, "{paid:?}");
    assert!(paid.1.contains("Rent: twice is 25.00, due in 2026"), "{paid:?}");
}

#[test]
fn text_that_is_not_money_or_a_time_is_refused_with_the_field_named() {
    let app = served();
    let not_money = pay(app.port, "what=Rent&amount=abc&due=2026-02-01T08%3A00%3A00Z");
    let not_a_time = pay(app.port, "what=Rent&amount=12.50&due=tomorrow");
    assert_eq!(not_money.0, 400, "{not_money:?}");
    assert!(not_money.1.contains("amount"), "{not_money:?}");
    assert_eq!(not_a_time.0, 400, "{not_a_time:?}");
    assert!(not_a_time.1.contains("due"), "{not_a_time:?}");
}
