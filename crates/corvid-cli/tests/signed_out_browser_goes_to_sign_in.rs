//! A browser with nobody signed in is sent to sign in (market readiness,
//! item 109; `docs/proposals/signed-out-browser-goes-to-sign-in.md`).
//!
//! Opening a page that needs a signed-in person used to show
//! "Unauthorized, authentication required" and a link back to the same
//! page. These tests start a real server and hold that a browser loading
//! a page is taken to the app's sign-in, that a posted form is told where
//! to sign in, and that a program calling the same routes still gets the
//! plain `401` it can read.

mod serve_support;

use std::process::{Child, Command};

const BOARD: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("project")
    roles:
        viewer: "board.view"
        editor: "board.view, board.edit"

type NewCard:
    title: String

traces: none

server board:
    route GET "/" -> html requires permission("board.view"):
        return "<h1>Board</h1>"

    route POST "/cards" form NewCard -> html requires permission("board.edit"):
        return "<p>added</p>"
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

fn served() -> Served {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, BOARD).unwrap();
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve")
        .arg(&src)
        .args(["--listen", "127.0.0.1:0", "--dev-sign-in"])
        .env("CORVID_SERVE_DATA_DIR", dir.path().join("state"))
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .env_remove("CORVID_PUBLIC_URL")
        .current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Served { child, port, _dir: dir }
}

fn browser() -> Vec<(String, String)> {
    vec![("Accept".to_string(), BROWSER.to_string())]
}

fn location(headers: &[(String, String)]) -> Option<&str> {
    headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.as_str())
}

#[test]
fn a_browser_loading_a_page_is_taken_to_sign_in() {
    let app = served();
    let (status, headers, body) = serve_support::request(app.port, "GET", "/", "", &browser()).expect("the page answers");
    assert_eq!(status, 303, "{body}");
    // Straight to the local page: an address that says Google, on the
    // way to it, looked as if the person were being sent to Google.
    // With the page it asked for, to return to once signed in.
    assert_eq!(location(&headers), Some("/auth/dev?next=%2F"), "{headers:?}");

    // The provider's own address still leads to the local page.
    let (status, headers, _) = serve_support::request(app.port, "GET", "/auth/google/login", "", &browser()).expect("sign-in answers");
    assert!(matches!(status, 302 | 303), "{status}");
    assert_eq!(location(&headers), Some("/auth/dev"), "{headers:?}");
    let (status, _, page) = serve_support::request(app.port, "GET", "/auth/dev", "", &browser()).expect("the sign-in page answers");
    assert_eq!(status, 200, "{page}");
}

#[test]
fn a_posted_form_is_told_where_to_sign_in() {
    let app = served();
    let (status, _, page) =
        serve_support::request_as(app.port, "POST", "/cards", "application/x-www-form-urlencoded", "title=Ship", &browser()).expect("the route answers");
    let page = page.as_str().unwrap_or_default().to_string();
    assert_eq!(status, 401, "{page}");
    assert!(page.contains("<a href=\"/auth/dev?next=%2F\">Sign in</a>"), "{page}");
    assert!(!page.contains(">Back<"), "{page}");
}

#[test]
fn a_program_still_gets_the_plain_refusal() {
    let app = served();
    let (status, headers, body) = serve_support::request(app.port, "GET", "/", "", &[]).expect("the route answers");
    assert_eq!(status, 401, "{body}");
    assert_eq!(location(&headers), None, "{headers:?}");
    assert_eq!(body["error"], "authentication required", "{body}");
}

/// The auth guide says a served route takes no API key: `corvid auth keys`
/// keeps keys in a store that no request is checked against, so a key sent
/// in any header is a caller nobody signed in. A tester issued a key and
/// tried three headers before finding that out (readiness item 95); the
/// guide now says so, and this holds the guide to the server. The day a
/// route does take a key, this fails and the guide is rewritten with it.
#[test]
fn a_key_in_a_header_is_not_a_way_in() {
    let app = served();
    for (header, value) in [("X-API-Key", "ck_live_example"), ("Authorization", "ApiKey ck_live_example"), ("Authorization", "Basic Y2s6Y2tfbGl2ZV9leGFtcGxl")] {
        let sent = vec![(header.to_string(), value.to_string())];
        let (status, _, body) = serve_support::request(app.port, "GET", "/", "", &sent).expect("the route answers");
        assert_eq!(status, 401, "`{header}: {value}` was taken as a caller: {body}");
        assert_eq!(body["error"], "authentication required", "{body}");
    }
    // A bearer token is how a granted assistant calls, and one that names
    // no grant is refused as a grant, not let in.
    let sent = vec![("Authorization".to_string(), "Bearer ck_live_example".to_string())];
    let (status, _, body) = serve_support::request(app.port, "GET", "/", "", &sent).expect("the route answers");
    assert_eq!(status, 401, "{body}");
}
