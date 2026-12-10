//! A person's browser is shown a route's failure as a page (market
//! readiness, item 18). A form posted to a route, or a link followed to
//! one, used to get the `{error, detail}` JSON body as raw text. A caller
//! that did not ask for a page still gets the JSON. Each test starts a
//! real server.

mod serve_support;

use std::process::{Child, Command};

const SHARES: &str = r#"type Split:
    people: Int

traces: none

server shares:
    route GET "/" -> html:
        return "<h1>Shares</h1>"

    route POST "/split" form Split -> html:
        return (100 / body.people).to_string()

    route GET "/each/{people: Int}" -> json Int:
        return 100 / path.people
"#;

const BROWSER: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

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
    std::fs::write(&src, SHARES).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.arg("serve").arg(&src).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

fn header(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

fn content_type(headers: &[(String, String)]) -> &str {
    headers.iter().find(|(name, _)| name == "content-type").map_or("", |(_, value)| value.as_str())
}

/// A form a person submits, whose route fails while running.
#[test]
fn a_form_whose_route_fails_gets_a_page_with_a_way_back() {
    let app = serve();
    let asked = [header("Accept", BROWSER), header("Referer", "http://localhost/?from=form")];
    let post = |form: &str, headers: &[(String, String)]| {
        serve_support::request_as(app.port, "POST", "/split", "application/x-www-form-urlencoded", form, headers).expect("the server answers")
    };

    // It works when the input is good, so the failure below is the route's.
    let (status, _, body) = post("people=4", &asked);
    // (The helper reads a body that is valid JSON as JSON.)
    assert_eq!((status, &body), (200, &serde_json::json!(25)));

    let (status, headers, body) = post("people=0", &asked);
    assert_eq!(status, 500, "{body}");
    assert!(content_type(&headers).starts_with("text/html"), "{headers:?}");
    let page = body.as_str().expect("a page, not JSON");
    assert!(page.starts_with("<!doctype html>") && page.contains("<h1>Internal Server Error</h1>"), "{page}");
    assert!(page.contains("<a href=\"/?from=form\">Back</a>"), "back to the page the form was on: {page}");
    assert!(!page.contains('{'), "no JSON on the page: {page}");

    // Input the route's record refuses is a page too.
    let (status, headers, body) = post("people=many", &asked);
    assert_eq!(status, 400, "{body}");
    assert!(content_type(&headers).starts_with("text/html"), "{headers:?}");
    assert!(body.as_str().is_some_and(|page| page.contains("<h1>Bad Request</h1>")), "{body}");

    // A script's `fetch`, which does not list `text/html`, gets the JSON.
    let (status, headers, body) = post("people=0", &[header("Accept", "*/*")]);
    assert_eq!(status, 500);
    assert!(content_type(&headers).starts_with("application/json"), "{headers:?}");
    assert!(body.get("error").is_some(), "{body}");
}

/// A link a person follows to a JSON route, a path nothing answers, and
/// what the page says compared with the JSON.
#[test]
fn a_followed_link_that_fails_gets_a_page_saying_what_the_json_says() {
    let app = serve();
    let get = |path: &str, headers: &[(String, String)]| serve_support::request(app.port, "GET", path, "", headers).expect("the server answers");
    let browser = [header("Accept", BROWSER)];

    // A success is untouched, whatever was asked for.
    let (status, headers, body) = get("/each/4", &browser);
    assert_eq!((status, &body), (200, &serde_json::json!(25)));
    assert!(content_type(&headers).starts_with("application/json"), "{headers:?}");

    for path in ["/each/0", "/each/many", "/nothing-here"] {
        let (json_status, _, json) = get(path, &[]);
        let (status, headers, body) = get(path, &browser);
        assert_eq!(status, json_status, "{path}: the page keeps the status");
        assert!(status >= 400, "{path}: {status}");
        assert!(content_type(&headers).starts_with("text/html"), "{path}: {headers:?}");
        let page = body.as_str().unwrap_or_else(|| panic!("{path}: a page, not {body}"));
        let said = json["detail"].as_str().filter(|detail| !detail.is_empty()).or(json["error"].as_str()).unwrap_or_else(|| panic!("{path}: {json}"));
        assert!(page.contains(said), "{path}: the page says `{said}`: {page}");
        assert!(page.contains("<a href=\"/\">Back</a>"), "{path}: {page}");
    }
}
