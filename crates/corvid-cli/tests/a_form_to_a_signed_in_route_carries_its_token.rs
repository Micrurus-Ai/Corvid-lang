//! A form to a route that requires a signed-in person can be submitted.
//!
//! `form_for("POST /route", ...)` used to make a form with no CSRF field.
//! A route that `requires authenticated` refuses a post without the token,
//! and a plain form cannot send the header that carries it, so the form
//! compiled and could never work: `403 csrf validation failed`. The second
//! AI tester (2026-12-13) said this is where a person would give up
//! (market readiness item 124).
//!
//! The form now carries the reserved field, as a form to an action does;
//! the page script fills it; and the route reads it from the form when the
//! header is absent, by the same double-submit check.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

const PROGRAM: &str = r#"import "std:ui" as ui
import "std:ui" use View

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("desk")
    roles:
        helper: "tickets.use"

type Note:
    text: String where len_between(1, 80)

type Search:
    q: String

traces: none

server desk:
    route GET "/" -> html requires authenticated:
        save = View(form_for("POST /notes", "Save note"))
        find = View(form_for("GET /find", "Find"))
        return ui.page("Desk", [save, find])

    route POST "/notes" form Note -> html requires authenticated:
        return ui.page("Saved", [ui.text("Saved: " + body.text)])

    route POST "/open" form Note -> html:
        return ui.page("Open", [ui.text("Open: " + body.text)])

    route GET "/find" query Search -> html:
        return ui.page("Found", [ui.text("Looked for " + query.q)])
"#;

const FORM: &str = "application/x-www-form-urlencoded";
const BROWSER: &str = "text/html,application/xhtml+xml";

fn text(body: serde_json::Value) -> String {
    body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string())
}

#[test]
fn a_form_to_a_signed_in_route_is_accepted_with_its_token_and_refused_without() {
    let home = tempfile::tempdir().unwrap();
    let project: &Path = home.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("corvid.toml"), "name = \"desk\"\nversion = \"0.1.0\"\n").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(project).args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    for key in ["CORVID_OAUTH_GOOGLE_CLIENT_ID", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "CORVID_PUBLIC_URL"] {
        command.env_remove(key);
    }
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let (status, headers, _) = serve_support::request_as(port, "POST", "/auth/dev", FORM, "name=ada&role=helper", &[]).expect("the sign-in page answers");
    assert_eq!(status, 302);
    let cookie = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next()?.strip_prefix(&format!("{wanted}=")).map(str::to_string))
            .unwrap_or_else(|| panic!("a `{wanted}` cookie in {headers:?}"))
    };
    let (session, csrf) = (cookie("corvid_session"), cookie("corvid_csrf"));
    let browser = vec![
        ("Cookie".to_string(), format!("corvid_session={session}; corvid_csrf={csrf}")),
        ("Accept".to_string(), BROWSER.to_string()),
        ("Referer".to_string(), "http://localhost/".to_string()),
    ];
    let post = |path: &str, body: &str| {
        let (status, _, answer) = serve_support::request_as(port, "POST", path, FORM, body, &browser).expect("the route answers");
        (status, text(answer))
    };

    let (status, _, page) = serve_support::request(port, "GET", "/", "", &browser).expect("the page answers");
    let page = text(page);
    let with_token = post("/notes", &format!("text=hello&corvid_csrf={csrf}"));
    let empty_token = post("/notes", "text=hello&corvid_csrf=");
    let no_token = post("/notes", "text=hello");
    let wrong_token = post("/notes", "text=hello&corvid_csrf=not-the-token");
    let open = post("/open", "text=hello&corvid_csrf=");
    let header = {
        let mut sent = browser.clone();
        sent.push(("X-CSRF-Token".to_string(), csrf.clone()));
        let (status, _, answer) = serve_support::request_as(port, "POST", "/notes", FORM, "text=hello", &sent).unwrap();
        (status, text(answer))
    };
    // A program (no `Accept: text/html`) that leaves the token out.
    let program = {
        let sent = vec![browser[0].clone()];
        let (status, _, answer) = serve_support::request_as(port, "POST", "/notes", FORM, "text=hello", &sent).unwrap();
        (status, answer)
    };
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(status, 200, "{page}");
    // The form that changes something carries the field, empty, for the page script to fill.
    assert!(
        page.contains("<form method=\"POST\" action=\"/notes\" data-corvid-route-form><input type=\"hidden\" name=\"corvid_csrf\" value=\"\">"),
        "{page}"
    );
    // A form that only reads carries none: a token in an address would be kept in history and logs.
    assert!(page.contains("<form method=\"GET\" action=\"/find\">"), "{page}");
    assert_eq!(page.matches("name=\"corvid_csrf\"").count(), 1, "{page}");
    // The page gets the script that fills the field.
    assert!(page.contains("/target/wasm/action-forms.js"), "{page}");

    // With the token in its field the post is accepted; the field is not taken for input.
    assert_eq!(with_token.0, 200, "{}", with_token.1);
    assert!(with_token.1.contains("Saved: hello"), "{}", with_token.1);
    // Without it, empty, or wrong, the post is refused: it fails closed.
    for (name, refused) in [("an empty field", &empty_token), ("no field", &no_token), ("a wrong token", &wrong_token)] {
        assert_eq!(refused.0, 403, "{name}: {}", refused.1);
    }
    // The refusal says how the token is sent (market readiness item 129):
    // to a program as `detail` beside the unchanged `error`, and to a
    // person on the page.
    assert_eq!(program.0, 403, "{}", program.1);
    assert_eq!(program.1["error"], "csrf validation failed", "{}", program.1);
    let how = program.1["detail"].as_str().unwrap_or_else(|| panic!("a detail in {}", program.1));
    assert!(how.contains("`corvid_csrf` cookie") && how.contains("`X-CSRF-Token` header") && how.contains("`form_for`"), "{how}");
    assert!(no_token.1.contains("X-CSRF-Token"), "the page says it too: {}", no_token.1);
    // A program that sends the header is unaffected.
    assert_eq!(header.0, 200, "{}", header.1);
    // A route that requires nobody ignores the field.
    assert_eq!(open.0, 200, "{}", open.1);
    assert!(open.1.contains("Open: hello"), "{}", open.1);
}

const FRAGMENT: &str = r#"identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("desk")
    roles:
        helper: "tickets.use"

traces: none

action close_ticket(id: Int) -> String requires permission("tickets.use"):
    return "closed " + id.to_string()

server desk:
    route GET "/" -> html:
        return "<main><h1>Ticket 1</h1>" + button_for(close_ticket, 1, "Close") + "</main>"
"#;

/// A page that is a fragment, with no `</body>`, got no page script, so
/// its form's token field stayed empty and a signed-in person could never
/// send it (#916). The script is now at the fragment's end.
#[test]
fn a_form_in_a_page_that_is_a_fragment_gets_the_script_that_sends_its_token() {
    let home = tempfile::tempdir().unwrap();
    let project: &Path = home.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.cor"), FRAGMENT).unwrap();
    std::fs::write(project.join("corvid.toml"), "name = \"desk\"\nversion = \"0.1.0\"\n").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(project).args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    for key in ["CORVID_OAUTH_GOOGLE_CLIENT_ID", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "CORVID_PUBLIC_URL"] {
        command.env_remove(key);
    }
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let (_, _, page) = serve_support::request(port, "GET", "/", "", &[("Accept".to_string(), BROWSER.to_string())]).expect("the page answers");
    let page = text(page);
    let _ = child.kill();
    let _ = child.wait();

    // The fragment is sent as a whole page around its own `main`
    // (a-part-of-a-page-is-sent-as-a-page.md).
    assert!(page.starts_with("<!doctype html><html><head>") && page.contains("<title>Ticket 1</title>"), "{page}");
    // First in `main`, the page's live region.
    let notice = corvid_runtime::page_look::NOTICE_REGION;
    assert!(page.contains(&format!("<body><main>{notice}<h1>Ticket 1</h1><form method=\"POST\" action=\"/actions/close_ticket\"")), "{page}");
    // The script that fills the token is at the end of the fragment.
    assert!(page.contains("</main><script type=\"module\" data-corvid-ui") && page.ends_with("/target/wasm/action-forms.js\"></script></body></html>"), "{page}");
}
