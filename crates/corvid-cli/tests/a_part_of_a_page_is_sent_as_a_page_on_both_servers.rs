//! A route that returns part of a page (`"<h1>Bonjour</h1>"`) is sent as a
//! whole page: the server's `page language`, a title from the part's first
//! heading, Corvid's look, and the part in `main`
//! (docs/proposals/a-part-of-a-page-is-sent-as-a-page.md, market readiness
//! item 285). It was sent bare, so a screen reader read it in a guessed
//! voice and announced it with an empty name.
//!
//! The same program runs under `corvid serve` and as a built server, and
//! both send each answer alike, whole bodies compared: a part is finished,
//! with the language only where the server declares one; a refusal keeps
//! its status; a whole page is sent as before; and a part a script fetches
//! (`Sec-Fetch-Dest: empty`, or htmx's `HX-Request`), or a browser loads as
//! something other than a page, is sent as it is.

mod serve_support;

use std::process::{Child, Command};

use corvid_runtime::page_icon::ICON_LINK;
use corvid_runtime::page_look::LOOK_LINK;

const PAGES: &str = r#"traces: none

server paris:
    page language: "fr"

    route GET "/bonjour" -> html:
        return "<h1>Bonjour</h1>"

    route GET "/sentence" -> html:
        return "<p>Write a name &amp; a date.</p>"

    route GET "/refused" -> html:
        return status 422 "<h1>Trop de places</h1>"

    route GET "/escaped" -> html:
        return "<header><h2 class=\"a>b\">Fish <em>&amp;</em> chips > 3</h2></header>"

    route GET "/picture" -> html:
        return "<img src=\"/x.png\" alt=\"\">"

    route GET "/whole" -> html:
        return "<!doctype html><html><head><title>Ganz</title></head><body><p>Ganz</p></body></html>"

    route GET "/doctype" -> html:
        return "<!DOCTYPE html><title>Boutique</title><p>Ouvert</p>"

    route GET "/no-head" -> html:
        return "<!doctype html><html><body><p>Ouvert</p></body></html>"

    route GET "/script" -> html:
        return "<!doctype html><script>let s = \"<html><style></head>\";</script><TITLE>Script</TITLE></HEAD><p>Ouvert</p>"

    route GET "/escaped-script" -> html:
        return "<!doctype html><script>let s = \"<!--<script>\"; let t = \"</script><html><style></head>\";</script><TITLE>Script</TITLE></HEAD><p>Ouvert</p>"

    route GET "/upper-case" -> html:
        return "<!doctype html><HTML><HEAD><STYLE>main</STYLE></HEAD><BODY><p>Ouvert</p></BODY></HTML>"

server plain:
    route GET "/hello" -> html:
        return "<h1>Hello</h1>"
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

/// What a server answered: its status, its `Vary`, and its body as text.
#[derive(Debug, PartialEq)]
struct Answered {
    status: u16,
    vary: Option<String>,
    body: String,
}

fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> Answered {
    let headers: Vec<(String, String)> = headers.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
    let (status, said, body) = serve_support::request_as(port, "GET", path, "text/plain", "", &headers).expect("the server answers");
    let vary = said.iter().find(|(name, _)| name == "vary").map(|(_, value)| value.clone());
    Answered { status, vary, body: body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()) }
}

/// The page a part is finished into, as `ui.page` would write it.
fn finished(lang: &str, title: &str, part: &str) -> String {
    format!(
        "<!doctype html><html{lang}><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title}</title>{ICON_LINK}{LOOK_LINK}</head><body><main>{notice}{part}</main></body></html>",
        // First in `main`, the live region every page with the look has.
        notice = corvid_runtime::page_look::NOTICE_REGION
    )
}

#[test]
fn both_servers_send_a_part_of_a_page_as_a_whole_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PAGES).unwrap();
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

    let fr = " lang=\"fr\"";
    let escaped_part = "<header><h2 class=\"a>b\">Fish <em>&amp;</em> chips > 3</h2></header>";
    let whole = format!("<!doctype html><html lang=\"fr\"><head><title>Ganz</title>{ICON_LINK}{LOOK_LINK}</head><body><p>Ganz</p></body></html>");
    // A whole page that leaves out its `<html>` or its head has the tags a
    // browser reads there written, so it says the language and gets the look.
    let doctype = format!("<!DOCTYPE html><html lang=\"fr\"><head><title>Boutique</title>{ICON_LINK}{LOOK_LINK}</head><p>Ouvert</p>");
    let no_head = format!("<!doctype html><html lang=\"fr\"><head>{ICON_LINK}{LOOK_LINK}</head><body><p>Ouvert</p></body></html>");
    // The tags inside a script's text are its text: the language goes on the
    // `<html>` a browser reads, the look before the real `</HEAD>`, and the
    // script is sent exactly as written. A page's own `<STYLE>` keeps
    // Corvid's look off it, in any case.
    let script_text = "<script>let s = \"<html><style></head>\";</script>";
    let script = format!("<!doctype html><html lang=\"fr\">{script_text}<TITLE>Script</TITLE>{ICON_LINK}{LOOK_LINK}</HEAD><p>Ouvert</p>");
    // After `<!--<script>` in a script's text, a browser reads the next
    // `</script>` as text: the tags after it are still the script's.
    let escaped_script_text = "<script>let s = \"<!--<script>\"; let t = \"</script><html><style></head>\";</script>";
    let escaped_script = format!("<!doctype html><html lang=\"fr\">{escaped_script_text}<TITLE>Script</TITLE>{ICON_LINK}{LOOK_LINK}</HEAD><p>Ouvert</p>");
    let upper_case = format!("<!doctype html><HTML lang=\"fr\"><HEAD><STYLE>main</STYLE>{ICON_LINK}</HEAD><BODY><p>Ouvert</p></BODY></HTML>");
    let cases: Vec<(&str, u16, String, &str)> = vec![
        // A heading: the declared language, the heading as the title.
        ("/bonjour", 200, finished(fr, "Bonjour", "<h1>Bonjour</h1>"), "<h1>Bonjour</h1>"),
        // No heading: the part's own text is the title, as written.
        ("/sentence", 200, finished(fr, "Write a name &amp; a date.", "<p>Write a name &amp; a date.</p>"), "<p>Write a name &amp; a date.</p>"),
        // A refusal keeps its status and is a whole page.
        ("/refused", 422, finished(fr, "Trop de places", "<h1>Trop de places</h1>"), "<h1>Trop de places</h1>"),
        // `<header>` is not `<head>`; the title's text has its tags taken
        // out and its `>` written so it cannot end the title early.
        ("/escaped", 200, finished(fr, "Fish &amp; chips &gt; 3", escaped_part), escaped_part),
        // No text at all: the route's path names the page.
        ("/picture", 200, finished(fr, "/picture", "<img src=\"/x.png\" alt=\"\">"), "<img src=\"/x.png\" alt=\"\">"),
        // A whole page is sent as before.
        ("/whole", 200, whole.clone(), whole.as_str()),
        // A page begun with a doctype that leaves out `<html>`, and one
        // that leaves out its head, are whole pages however they are asked
        // for.
        ("/doctype", 200, doctype.clone(), doctype.as_str()),
        ("/no-head", 200, no_head.clone(), no_head.as_str()),
        ("/script", 200, script.clone(), script.as_str()),
        ("/escaped-script", 200, escaped_script.clone(), escaped_script.as_str()),
        ("/upper-case", 200, upper_case.clone(), upper_case.as_str()),
        // A server with no `page language` says none; it is not guessed.
        ("/hello", 200, finished("", "Hello", "<h1>Hello</h1>"), "<h1>Hello</h1>"),
    ];
    for (path, status, page, part) in &cases {
        for asked in [vec![], vec![("Accept", "text/html")], vec![("Sec-Fetch-Dest", "document")], vec![("Sec-Fetch-Dest", "iframe")]] {
            let from_serve = get(served.1, path, &asked);
            assert_eq!((from_serve.status, &from_serve.body), (*status, page), "{path} asked with {asked:?}");
            assert!(from_serve.vary.as_deref().is_some_and(|vary| vary.contains("Sec-Fetch-Dest") && vary.contains("HX-Request")), "{path}: {from_serve:?}");
            assert_eq!(get(built.1, path, &asked), from_serve, "{path} asked with {asked:?}: the two servers send the same page");
            if *path == "/script" {
                assert_eq!(from_serve.body.matches(script_text).count(), 1, "the script is sent byte for byte: {}", from_serve.body);
            }
            if *path == "/escaped-script" {
                assert_eq!(from_serve.body.matches(escaped_script_text).count(), 1, "the script is sent byte for byte: {}", from_serve.body);
            }
        }
        // A part a script fetches is sent as it is, to swap into its page,
        // as is one a browser loads as something other than a page.
        for asked in [vec![("Sec-Fetch-Dest", "empty")], vec![("HX-Request", "true")], vec![("Sec-Fetch-Dest", "empty"), ("Accept", "text/html")], vec![("Sec-Fetch-Dest", "image")]] {
            let from_serve = get(served.1, path, &asked);
            assert_eq!((from_serve.status, from_serve.body.as_str()), (*status, *part), "{path} fetched with {asked:?}");
            assert_eq!(get(built.1, path, &asked), from_serve, "{path} fetched with {asked:?}: the two servers send the same part");
        }
    }
}
