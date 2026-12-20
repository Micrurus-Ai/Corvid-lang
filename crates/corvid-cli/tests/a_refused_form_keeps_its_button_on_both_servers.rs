//! A form drawn by `form_for` says which form it is, in a hidden
//! `corvid_form` field holding the number the compiler gave that call, and
//! a refused form comes back with the words its source put on the button
//! (market readiness, item 228;
//! docs/proposals/a-refused-form-keeps-its-buttons-words.md). `corvid
//! serve` and a built server draw the same forms and answer every post
//! with the same page.

mod serve_support;

use std::process::{Child, Command};

const LIBRARY: &str = r#"type Hold:
    book: String where len_between(1, 80)
    days: Int where between(1, 30)

type Book:
    title: String where len_between(1, 80)

type Search:
    words: String

action place_hold(hold: Hold) -> String requires anyone:
    return hold.book

action cancel_hold(hold: Hold) -> String requires anyone:
    return hold.book

traces: none

server library:
    route GET "/" -> html:
        words = "Cancel " + "it"
        page = form_for(place_hold, "Hold this book")
        page = page + form_for("POST /books", "Add book")
        page = page + form_for(cancel_hold, words)
        page = page + form_for(place_hold, "Reserve")
        return page + form_for("GET /search", "Find")

    route POST "/books" form Book -> html:
        return body.title

    route GET "/search" query Search -> html:
        return query.words
"#;

const BROWSER: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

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
    std::fs::write(dir.path().join("main.cor"), LIBRARY).unwrap();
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

fn browser() -> Vec<(String, String)> {
    vec![("Accept".to_string(), BROWSER.to_string()), ("Referer".to_string(), "http://localhost/".to_string())]
}

/// The page a browser gets for `form` posted to `path`.
fn page(port: u16, path: &str, form: &str) -> (u16, String) {
    let (status, _, body) =
        serve_support::request_as(port, "POST", path, "application/x-www-form-urlencoded", form, &browser()).expect("the server answers");
    (status, body.as_str().unwrap_or_else(|| panic!("{path} {form}: a page, not {body}")).to_string())
}

fn button(page: &str) -> &str {
    let (_, after) = page.split_once("<button type=\"submit\">").unwrap_or_else(|| panic!("a form with a button: {page}"));
    after.split_once("</button>").expect("the button closes").0
}

#[test]
fn both_servers_draw_each_form_with_its_number_and_give_a_refused_form_its_own_button() {
    let (served, built) = (served(), built());

    // The page of forms is the same from both, and each form that posts
    // says its number; the form that asks by `GET` puts nothing in its
    // address.
    let front = |port: u16| {
        let (status, _, body) = serve_support::request(port, "GET", "/", "", &browser()).expect("the server answers");
        assert_eq!(status, 200, "{body}");
        body.as_str().unwrap_or_else(|| panic!("a page, not {body}")).to_string()
    };
    let drawn = front(served.1);
    assert_eq!(front(built.1), drawn, "the two servers draw the forms alike");
    for number in 1..=4 {
        assert_eq!(drawn.matches(&format!("<input type=\"hidden\" name=\"corvid_form\" value=\"{number}\">")).count(), 1, "form {number}: {drawn}");
    }
    let search = drawn.split("<form method=\"GET\"").nth(1).expect("the search form");
    assert!(!search.contains("corvid_form"), "a GET form sends no number: {search}");

    for (path, form, words) in [
        ("/actions/place_hold", "corvid_csrf=&corvid_form=1&book=&days=3", "Hold this book"),
        ("/actions/place_hold", "corvid_csrf=&corvid_form=4&book=&days=3", "Reserve"),
        ("/books", "corvid_csrf=&corvid_form=2&title=", "Add book"),
        // A number for a form that posts elsewhere, a label worked out as
        // the page is drawn, and no number: the button says what it says
        // without one.
        ("/actions/place_hold", "corvid_csrf=&corvid_form=2&book=&days=3", "Place hold"),
        ("/actions/cancel_hold", "corvid_csrf=&corvid_form=3&book=&days=3", "Cancel hold"),
        ("/books", "corvid_csrf=&title=", "Send"),
    ] {
        let (status, from_serve) = page(served.1, path, form);
        assert_eq!(status, 400, "{path} {form}: {from_serve}");
        assert_eq!(button(&from_serve), words, "{path} {form}: {from_serve}");
        let (status, from_built) = page(built.1, path, form);
        assert_eq!(status, 400, "{path} {form}: {from_built}");
        assert_eq!(from_built, from_serve, "{path} {form}: the two servers answer alike");
    }

    // A form that is not refused is the action's input and nothing else:
    // its number is the form's, not a field the action reads.
    for running in [&served, &built] {
        let (status, _, body) = serve_support::request_as(
            running.1,
            "POST",
            "/actions/place_hold",
            "application/x-www-form-urlencoded",
            "corvid_csrf=&corvid_form=1&book=Dune&days=3",
            &[],
        )
        .expect("the server answers");
        assert_eq!(status, 200, "{body}");
    }
}
