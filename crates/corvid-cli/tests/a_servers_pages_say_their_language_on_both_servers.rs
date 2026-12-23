//! A server says once what language its pages are written in:
//! `page language: "fr"` (docs/proposals/a-servers-pages-say-their-language.md,
//! market readiness item 240). A page from `ui.page` started `<html>` with
//! no `lang`, so a screen reader guessed the voice to read it in.
//!
//! The same program runs under `corvid serve` and as a built server, and
//! both send each page alike: a page that says no language is given the
//! server's; a page that says its own (`ui.page_in_language`, or the
//! program's own HTML) keeps it; a part of a page is sent as a whole page
//! that says it (`a_part_of_a_page_is_sent_as_a_page_on_both_servers`);
//! and a server that declares no language sends its pages as before.

mod serve_support;

use std::process::{Child, Command};

const LIBRARY: &str = r#"import "std:ui" as ui

traces: none

server bibliotheque:
    page language: "fr"

    route GET "/" -> html:
        return ui.page("Bibliothèque", [ui.text("Bienvenue")])

    route GET "/english" -> html:
        return ui.page_in_language("en", "Library", [ui.text("Welcome")])

    route GET "/eigene" -> html:
        return "<!doctype html><html lang=\"de\"><head><title>Bücherei</title></head><body><main><h1>Willkommen</h1></main></body></html>"

    route GET "/fragment" -> html:
        return "<h1>Bonjour</h1>"

server library:
    route GET "/plain" -> html:
        return ui.page("Library", [ui.text("Welcome")])
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings(command: &mut Command, data: &std::path::Path) {
    command.env("CORVID_SERVE_DATA_DIR", data).env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET);
}

/// What a server answered: its status and its body as text.
fn get(port: u16, path: &str) -> (u16, String) {
    let headers = vec![("Accept".to_string(), "text/html".to_string())];
    let (status, _, body) = serve_support::request_as(port, "GET", path, "text/plain", "", &headers).expect("the server answers");
    (status, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

/// The page's `<html ...>` start tag, as it was sent.
fn html_tag(page: &str) -> Option<&str> {
    let start = page.find("<html")?;
    let end = start + page[start..].find('>')?;
    Some(&page[start..=end])
}

#[test]
fn both_servers_write_the_declared_language_on_a_page_that_says_none() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), LIBRARY).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();

    let mut built = serve_support::built_server(dir.path());
    settings(&mut built, &data);
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    settings(&mut serve, &data);
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    let served = Running(child, port);

    for (path, tag) in [
        // `ui.page` says no language: the server's is written.
        ("/", Some("<html lang=\"fr\">")),
        // A page that says its own keeps it.
        ("/english", Some("<html lang=\"en\">")),
        ("/eigene", Some("<html lang=\"de\">")),
        // A part of a page is sent as a whole page, which says the
        // server's language (a-part-of-a-page-is-sent-as-a-page.md).
        ("/fragment", Some("<html lang=\"fr\">")),
        // A server that declares no language sends its pages as before.
        ("/plain", Some("<html>")),
    ] {
        let from_serve = get(served.1, path);
        assert_eq!(from_serve.0, 200, "{path}: {from_serve:?}");
        assert_eq!(html_tag(&from_serve.1), tag, "{path}: {}", from_serve.1);
        assert_eq!(from_serve.1.matches("lang=").count(), usize::from(tag.is_some_and(|tag| tag.contains("lang="))), "{path}: one language, never two: {}", from_serve.1);
        assert_eq!(get(built.1, path), from_serve, "{path}: the two servers send the same page");
    }
    assert!(get(served.1, "/fragment").1.contains("<h1>Bonjour</h1>"));
}

/// `corvid check` warns once about the server of pages that says no
/// language, by name, with the line to add, and still passes the program.
#[test]
fn check_names_the_server_whose_pages_say_no_language() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), LIBRARY).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["check", "main.cor"]).current_dir(dir.path()).output().expect("run corvid check");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "a warning does not stop the program: {said}");
    assert_eq!(said.matches("W0702").count(), 1, "{said}");
    assert!(said.contains("the pages of server `library` do not say their language: add `page language: \"en\"` (or the language they are written in) to the server"), "{said}");
    assert!(!said.contains("server `bibliotheque` do not"), "{said}");
}
