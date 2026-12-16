//! What a person's browser is answered when a request did not simply
//! succeed (docs/proposals/failure-pages-in-a-built-server.md).
//!
//! A program's routes and actions answer data. A browser showing that data
//! to a person would show raw JSON, so a request that asks for a page
//! (`text/html` in `Accept`) gets:
//! - a route's failure as a small page with the same status and the same
//!   words, and a link back ([`failure_page`]);
//! - where to sign in, when nobody is signed in ([`sign_in`]);
//! - for a form posted to an action, a redirect back to the page it came
//!   from when the action ran, and a page when it did not ([`action_form`]).
//!
//! Every Corvid server answers from here. This takes what a server knows
//! of the request as plain text and gives back a status, a `Location` or a
//! page; reading headers and building the response is the server's part.
//!
//! The way back is only ever a path on this server's own origin
//! ([`back_path`]), so an answer can never send a browser elsewhere.

use reqwest::Url;

/// A browser's answer: a status, and a redirect or a page.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrowserAnswer {
    pub status: u16,
    pub location: Option<String>,
    pub page: Option<String>,
}

/// True when the request lists `text/html` in `Accept`: a person's browser
/// loading a page or submitting a form. `*/*`, which `fetch` and
/// command-line clients send, does not count.
pub fn accepts_page(accept: Option<&str>) -> bool {
    accept.is_some_and(|accept| accept.split(',').any(|part| part.trim().starts_with("text/html")))
}

/// True when the body is a form a browser posts.
pub fn is_form(content_type: Option<&str>) -> bool {
    media_type_is(content_type, "application/x-www-form-urlencoded")
}

/// True when an answer's body is JSON.
pub fn is_json(content_type: Option<&str>) -> bool {
    media_type_is(content_type, "application/json")
}

fn media_type_is(content_type: Option<&str>, wanted: &str) -> bool {
    content_type.and_then(|value| value.split(';').next()).is_some_and(|media| media.trim().eq_ignore_ascii_case(wanted))
}

/// The words a status is known by, such as `Not Found`.
fn reason(status: u16) -> Option<&'static str> {
    http::StatusCode::from_u16(status).ok().and_then(|status| status.canonical_reason())
}

/// What a `{error, detail}` failure says to a person: its detail, or its
/// error code when it has no detail, or the status's own words.
pub fn refusal_detail(json: &serde_json::Value, status: u16) -> String {
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).unwrap_or("");
    match (text("error"), text("detail")) {
        ("", "") => reason(status).unwrap_or("refused").to_string(),
        (error, "") => error.to_string(),
        (_, detail) => detail.to_string(),
    }
}

/// A route's failure, `status` with the JSON body `json`, as the page a
/// browser is shown: the status's words, what the JSON said, and a link to
/// `back`.
pub fn failure_page(status: u16, json: &serde_json::Value, back: &str) -> String {
    page(reason(status).unwrap_or("The request failed"), &refusal_detail(json, status), back)
}

/// The app's sign-in links for `providers`, by name in order: each is the
/// `/auth/<provider>/login` route the identity block serves.
pub fn sign_in_ways<'a>(providers: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut providers: Vec<&String> = providers.collect();
    providers.sort();
    providers.dedup();
    providers.into_iter().map(|provider| format!("/auth/{provider}/login")).collect()
}

/// What a browser with nobody signed in is given. Loading a page of an
/// app with one way to sign in goes straight there (`303`). Anything
/// else (a form that was posted, or several providers to choose from)
/// is a `401` page with a link for each way. `None` when the app has no
/// way to sign in, which leaves the plain failure page.
pub fn sign_in(ways: &[String], loading_a_page: bool) -> Option<BrowserAnswer> {
    match ways {
        [] => None,
        [only] if loading_a_page => {
            // A way that could not be a header's value is not offered.
            http::HeaderValue::from_str(only).ok()?;
            Some(BrowserAnswer { status: 303, location: Some(only.clone()), page: None })
        }
        ways => {
            let links: String = ways
                .iter()
                .map(|way| {
                    let provider = way.trim_start_matches("/auth/").trim_end_matches("/login");
                    let label = if ways.len() == 1 { "Sign in".to_string() } else { format!("Sign in with {provider}") };
                    format!("<p><a href=\"{}\">{}</a></p>", escape(way), escape(&label))
                })
                .collect();
            let mut page = format!(
                "<!doctype html><html><head><meta charset=\"utf-8\"><title>Sign in</title></head><body><main><h1>Sign in</h1><p>You need to sign in to do that.</p>{links}</main></body></html>"
            );
            crate::page_look::with_look(&mut page);
            Some(BrowserAnswer { status: 401, location: None, page: Some(page) })
        }
    }
}

/// The one small page a browser is shown when something did not happen.
fn page(heading: &str, detail: &str, back: &str) -> String {
    let mut page = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{h}</title></head><body><main><h1>{h}</h1><p>{d}</p><p><a href=\"{b}\">Back</a></p></main></body></html>",
        h = escape(heading),
        d = escape(detail),
        b = escape(back),
    );
    crate::page_look::with_look(&mut page);
    page
}

/// Public text for a declared error an action returned, as a form's
/// answer shows it.
pub fn returned_error_detail(json: &serde_json::Value) -> String {
    match json.get("err") {
        Some(serde_json::Value::String(message)) => message.clone(),
        Some(value) => value.to_string(),
        None => "Return to the page to see its current state.".to_string(),
    }
}

/// What a browser's form posted to `action` is answered: the action
/// answered `status` with the JSON body `json`, and `returned_error` says
/// whether that answer is a declared error it returned. A run that
/// succeeded goes back to the page it came from (`303`); anything else is
/// a page saying what happened, with the status the action answered.
///
/// `json` is read only when a page is shown, so a server may pass a
/// closure that reads the body only then.
pub fn action_form(status: u16, json: impl FnOnce() -> serde_json::Value, returned_error: bool, action: &str, back: String) -> BrowserAnswer {
    let succeeded = (200..300).contains(&status);
    let returned_error = returned_error && succeeded;
    if succeeded && status != 202 && !returned_error {
        return BrowserAnswer { status: 303, location: Some(back), page: None };
    }
    let json = json();
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let (heading, detail) = if returned_error {
        (format!("{action} returned an error"), returned_error_detail(&json))
    } else if status == 202 {
        (format!("{action} is waiting for approval"), format!("Approval {}", text("approval_id")))
    } else {
        (format!("{action} did not run"), refusal_detail(&json, status))
    };
    BrowserAnswer { status, location: None, page: Some(page(&heading, &detail, &back)) }
}

/// What a server knows of the request it is answering, as plain text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked<'a> {
    /// Whether the request loads a page (`GET`) and does not post one.
    pub loading_a_page: bool,
    pub accept: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub referer: Option<&'a str>,
    pub host: Option<&'a str>,
}

/// The answer a server was about to send.
#[derive(Debug, Clone, Copy)]
pub struct Answered<'a> {
    pub status: u16,
    pub content_type: Option<&'a str>,
    pub body: &'a str,
    /// The action the request called, when it called one, and whether the
    /// answer is a declared error the action returned.
    pub action: Option<(&'a str, bool)>,
}

/// The answer a browser gets in place of `answered`, or `None` to send
/// `answered` as it is. A request that did not ask for a page is never
/// changed. A form posted to an action gets [`action_form`]'s answer.
/// Any other failure whose body is JSON becomes [`failure_page`], or
/// [`sign_in`]'s answer when nobody is signed in and `ways` has a way.
///
/// `corvid serve` makes these same calls in this order from its own
/// adapter (`serve_cmd/browser_form.rs`), which reads an answer's body
/// only once it knows a page will show it. The two are held equal by
/// `a_browser_is_answered_alike_by_both_servers` in
/// `crates/corvid-cli/tests/native_routes.rs`.
pub fn for_browser(asked: &Asked<'_>, answered: &Answered<'_>, ways: &[String], public_base: Option<&str>) -> Option<BrowserAnswer> {
    if !accepts_page(asked.accept) {
        return None;
    }
    let back = || back_path(asked.referer, asked.host, public_base);
    let json = || serde_json::from_str(answered.body).unwrap_or(serde_json::Value::Null);
    if let Some((action, returned_error)) = answered.action {
        if is_form(asked.content_type) {
            return Some(action_form(answered.status, json, returned_error, action, back()));
        }
    }
    if !(400..600).contains(&answered.status) || !is_json(answered.content_type) {
        return None;
    }
    if answered.status == 401 {
        if let Some(answer) = sign_in(ways, asked.loading_a_page) {
            return Some(answer);
        }
    }
    Some(BrowserAnswer { status: answered.status, location: None, page: Some(failure_page(answered.status, &json(), &back())) })
}

/// The server's own origin: the configured public base URL, or, without
/// one, the request's `Host` (refused when it carries credentials). The
/// one rule every check that compares a request's origin uses.
pub fn own_origin(host: Option<&str>, public_base: Option<&str>) -> Option<Url> {
    match public_base {
        Some(base) => Url::parse(base).ok(),
        None => host
            .and_then(|host| host.parse::<http::uri::Authority>().ok())
            .filter(|authority| !authority.as_str().contains('@'))
            .and_then(|authority| Url::parse(&format!("http://{authority}")).ok()),
    }
}

/// The path of the page the request came from, when `referer` has this
/// server's own origin; `/` otherwise. Only a path is ever returned, never
/// a host.
pub fn back_path(referer: Option<&str>, host: Option<&str>, public_base: Option<&str>) -> String {
    let own = own_origin(host, public_base);
    let referer = referer.and_then(|referer| Url::parse(referer).ok());
    let (Some(own), Some(referer)) = (own, referer) else { return "/".into() };
    if !matches!(referer.scheme(), "http" | "https") || referer.origin() != own.origin() {
        return "/".into();
    }
    let mut path = referer.path().to_string();
    if let Some(query) = referer.query() {
        path.push('?');
        path.push_str(query);
    }
    // A path that begins `//` would be read as another host.
    if !path.starts_with('/') || path.starts_with("//") {
        return "/".into();
    }
    path
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_ways_to_sign_in_are_offered_and_none_is_chosen() {
        let ways = ["/auth/github/login".to_string(), "/auth/google/login".to_string()];
        for loading_a_page in [true, false] {
            let answer = sign_in(&ways, loading_a_page).expect("a sign-in page");
            assert_eq!((answer.status, answer.location), (401, None));
        }
        // One way: loading a page goes there, a posted form is told where.
        let one = ["/auth/google/login".to_string()];
        let taken = sign_in(&one, true).expect("a redirect");
        assert_eq!((taken.status, taken.location.as_deref()), (303, Some("/auth/google/login")));
        assert_eq!(sign_in(&one, false).expect("a page").status, 401);
        // No identity provider at all: the plain failure page stays.
        assert!(sign_in(&[], true).is_none());
    }

    #[test]
    fn back_goes_only_to_this_servers_own_pages() {
        let back = |referer: &str| back_path(Some(referer), Some("app.example:8080"), None);
        assert_eq!(back("http://app.example:8080/board/7?tab=done#top"), "/board/7?tab=done");
        assert_eq!(back("https://app.example:8080"), "/");
        assert_eq!(back("https://evil.example/board"), "/", "another host is never a destination");
        assert_eq!(back("http://app.example:8080//evil.example/x"), "/", "a path read as a host is refused");
        assert_eq!(back("javascript:alert(1)"), "/");
        assert_eq!(back_path(None, Some("app.example:8080"), None), "/");
    }

    #[test]
    fn a_typed_error_is_visible_and_escaped_while_an_ordinary_record_redirects() {
        let body = serde_json::json!({ "tag": "err", "err": "Try <again>" });
        let ordinary = action_form(200, || body.clone(), false, "submit", "/app".into());
        assert_eq!((ordinary.status, ordinary.location.as_deref()), (303, Some("/app")));
        let error = action_form(200, || body.clone(), true, "submit", "/app".into());
        assert_eq!(error.status, 200);
        let html = error.page.expect("a page");
        assert!(html.contains("Try &lt;again&gt;"));
        assert!(html.contains("href=\"/app\""));
    }

    #[test]
    fn a_failure_page_says_what_the_json_said() {
        let page = failure_page(404, &serde_json::json!({ "error": "no_such_route", "detail": "nothing is served at <here>" }), "/");
        assert!(page.contains("<h1>Not Found</h1>") && page.contains("nothing is served at &lt;here&gt;"), "{page}");
        assert_eq!(refusal_detail(&serde_json::json!({ "error": "no_such_route" }), 404), "no_such_route");
        assert_eq!(refusal_detail(&serde_json::Value::Null, 404), "Not Found");
    }

    #[test]
    fn only_a_request_listing_html_asked_for_a_page() {
        assert!(accepts_page(Some("text/html,application/xhtml+xml")));
        assert!(!accepts_page(Some("application/json")) && !accepts_page(Some("*/*")) && !accepts_page(None));
        assert!(is_form(Some("application/x-www-form-urlencoded; charset=utf-8")) && !is_form(Some("application/json")));
    }

    #[test]
    fn only_a_request_that_asked_for_a_page_is_answered_one() {
        let failed = Answered { status: 500, content_type: Some("application/json"), body: r#"{"error":"handler_failed","detail":"It <broke>."}"#, action: None };
        let browser = Asked { accept: Some("text/html,*/*;q=0.8"), host: Some("app.test"), referer: Some("http://app.test/list?page=2"), ..Asked::default() };
        assert_eq!(for_browser(&Asked { accept: Some("*/*"), ..browser }, &failed, &[], None), None);
        let page = for_browser(&browser, &failed, &[], None).expect("a page");
        assert_eq!((page.status, &page.location), (500, &None));
        let html = page.page.expect("a page");
        assert!(html.contains("It &lt;broke&gt;.") && html.contains("href=\"/list?page=2\""), "{html}");
        // A success, and a failure that is not JSON, are sent as they are.
        assert_eq!(for_browser(&browser, &Answered { status: 200, ..failed }, &[], None), None);
        assert_eq!(for_browser(&browser, &Answered { content_type: Some("text/html; charset=utf-8"), ..failed }, &[], None), None);
    }

    #[test]
    fn nobody_signed_in_is_shown_where_to_sign_in() {
        let refused = Answered { status: 401, content_type: Some("application/json"), body: r#"{"error":"unauthenticated"}"#, action: None };
        let loading = Asked { loading_a_page: true, accept: Some("text/html"), ..Asked::default() };
        let ways = ["/auth/google/login".to_string()];
        let there = for_browser(&loading, &refused, &ways, None).expect("a redirect");
        assert_eq!((there.status, there.location.as_deref()), (303, Some("/auth/google/login")));
        // An app with no way to sign in shows the plain failure.
        let plain = for_browser(&loading, &refused, &[], None).expect("a page");
        assert_eq!(plain.status, 401);
        assert!(plain.page.is_some_and(|page| page.contains("<h1>Unauthorized</h1>")));
    }

    #[test]
    fn a_form_posted_to_an_action_goes_back_or_says_what_happened() {
        let form = Asked { accept: Some("text/html"), content_type: Some("application/x-www-form-urlencoded"), host: Some("app.test"), referer: Some("http://app.test/board"), ..Asked::default() };
        let ran = Answered { status: 200, content_type: Some("application/json"), body: r#"{"tag":"err","err":"Too late"}"#, action: Some(("rename", false)) };
        let back = for_browser(&form, &ran, &[], None).expect("a redirect");
        assert_eq!((back.status, back.location.as_deref()), (303, Some("/board")));
        let returned = for_browser(&form, &Answered { action: Some(("rename", true)), ..ran }, &[], None).expect("a page");
        assert_eq!(returned.status, 200);
        assert!(returned.page.is_some_and(|page| page.contains("rename returned an error") && page.contains("Too late")));
        // Nobody signed in: the form's page says so; it is not sent away.
        let refused = Answered { status: 401, body: r#"{"error":"unauthenticated"}"#, ..ran };
        let said = for_browser(&form, &refused, &["/auth/google/login".to_string()], None).expect("a page");
        assert_eq!((said.status, said.location), (401, None));
        assert!(said.page.is_some_and(|page| page.contains("rename did not run")));
        // The same action called with JSON by a page's script keeps its JSON.
        assert_eq!(for_browser(&Asked { content_type: Some("application/json"), accept: Some("*/*"), ..form }, &ran, &[], None), None);
    }
}
