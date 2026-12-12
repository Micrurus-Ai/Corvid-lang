//! Answering a plain browser form posted to an action (B10-2b-5).
//!
//! An action returns data, not a page. A form a person submits from a page
//! (`application/x-www-form-urlencoded` asking for `text/html`) therefore
//! gets:
//! - `303 See Other` back to the page it came from, when the action
//!   succeeded. The page is read from `Referer` and used only when it names
//!   this server's own host, and only as a path, so the answer can never
//!   send the browser elsewhere. Otherwise it goes to `/`.
//! - a small HTML page naming what went wrong, with a link back, when the
//!   input was refused or the action failed;
//! - a page with the approval's id when the action is waiting for one.
//!
//! JSON callers, and forms submitted by the page script with `fetch`, get
//! the action's ordinary answer.
//!
//! The same holds for every other route ([`failures_as_pages`]): a
//! request that lists `text/html` in `Accept`, which a browser does when a
//! person follows a link or submits a form and a script's `fetch` does
//! not, gets a failure as that small page instead of the JSON body shown
//! as raw text. The page says what the JSON said and no more, with one
//! exception: when nobody is signed in, the answer is where to sign in
//! ([`sign_in_answer`]).
//!
//! A plain form cannot set the `X-CSRF-Token` header, so it carries the
//! token in the reserved `corvid_csrf` field; [`with_form_csrf`] moves it
//! into the header the one double-submit check reads.

use axum::body::Bytes;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use corvid_types::action_input::CSRF_FORM_FIELD;

/// True for a form a browser posted and expects a page back from.
pub(super) fn wants_page(headers: &HeaderMap) -> bool {
    is_form(headers) && accepts_page(headers)
}

/// True when the request lists `text/html` in `Accept`: a person's
/// browser loading a page or submitting a form. `*/*`, which `fetch` and
/// command-line clients send, does not count.
pub(super) fn accepts_page(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|accept| accept.split(',').any(|part| part.trim().starts_with("text/html")))
}

/// Every route's failure, for a browser that asked for a page: the JSON
/// `{error, detail}` body becomes a page with the same status, the same
/// words and a link back. Anything else passes through untouched: a
/// success, a failure that is already a page, a caller that did not list
/// `text/html`. Headers the failure carried (a cookie, a trace id) stay.
pub(super) async fn failures_as_pages(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<super::ServeState>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if !accepts_page(request.headers()) {
        return next.run(request).await;
    }
    let asked = request.headers().clone();
    let loading_a_page = request.method() == axum::http::Method::GET;
    let answer = next.run(request).await;
    let status = answer.status();
    let is_json = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"));
    if !(status.is_client_error() || status.is_server_error()) || !is_json {
        return answer;
    }
    let (parts, body) = answer.into_parts();
    let body = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    let reason = status.canonical_reason().unwrap_or("The request failed");
    let base = state.auth_context.as_ref().and_then(|ctx| ctx.public_base_url.as_deref());
    // Nobody is signed in: the answer is where to sign in, not a dead end.
    if status == StatusCode::UNAUTHORIZED {
        if let Some(answer) = state.auth_context.as_ref().and_then(|ctx| sign_in_answer(&sign_in_ways(ctx), loading_a_page)) {
            return answer;
        }
    }
    let mut page = failure_page(status, reason, &refusal_detail(&json, status), &back_path(&asked, base));
    for (name, value) in &parts.headers {
        if name != header::CONTENT_TYPE && name != header::CONTENT_LENGTH {
            page.headers_mut().append(name.clone(), value.clone());
        }
    }
    page
}

/// What a `{error, detail}` failure says to a person: its detail, or its
/// error code when it has no detail, or the status's own words.
fn refusal_detail(json: &serde_json::Value, status: StatusCode) -> String {
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).unwrap_or("");
    match (text("error"), text("detail")) {
        ("", "") => status.canonical_reason().unwrap_or("refused").to_string(),
        (error, "") => error.to_string(),
        (_, detail) => detail.to_string(),
    }
}

/// The app's sign-in links, by provider name in order: each is the
/// `/auth/<provider>/login` route the identity block already serves, which
/// under `--dev-sign-in` leads to the development sign-in page.
fn sign_in_ways(ctx: &crate::serve_auth::context::AuthContext) -> Vec<String> {
    let mut providers: Vec<&String> = ctx.providers.keys().chain(ctx.dev_sign_in.iter().flat_map(|dev| dev.providers.iter())).collect();
    providers.sort();
    providers.dedup();
    providers.into_iter().map(|provider| format!("/auth/{provider}/login")).collect()
}

/// What a browser with nobody signed in is given. Loading a page of an
/// app with one way to sign in goes straight there (`303`). Anything
/// else (a form that was posted, or several providers to choose from)
/// is a `401` page with a link for each way. `None` when the app has no
/// way to sign in, which leaves the plain failure page.
fn sign_in_answer(ways: &[String], loading_a_page: bool) -> Option<Response> {
    match ways {
        [] => None,
        [only] if loading_a_page => {
            let location = HeaderValue::from_str(only).ok()?;
            Some((StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response())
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
            let page = format!(
                "<!doctype html><html><head><meta charset=\"utf-8\"><title>Sign in</title></head><body><main><h1>Sign in</h1><p>You need to sign in to do that.</p>{links}</main></body></html>"
            );
            let mut page = page;
            super::with_look(&mut page);
            Some((StatusCode::UNAUTHORIZED, Html(page)).into_response())
        }
    }
}

/// The one small page a browser is shown when something did not happen.
fn failure_page(status: StatusCode, heading: &str, detail: &str, back: &str) -> Response {
    let page = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{h}</title></head><body><main><h1>{h}</h1><p>{d}</p><p><a href=\"{b}\">Back</a></p></main></body></html>",
        h = escape(heading),
        d = escape(detail),
        b = escape(back),
    );
    let mut page = page;
    super::with_look(&mut page);
    (status, Html(page)).into_response()
}

fn is_form(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/x-www-form-urlencoded"))
}

/// The headers the policy check reads: as sent, or, for a form without an
/// `X-CSRF-Token` header, with the token from its `corvid_csrf` field. The
/// token is checked by the same double-submit rule either way; only where
/// the copy travels changes. An empty or missing field leaves the header
/// absent, so the post is refused: it fails closed.
pub(super) fn with_form_csrf(headers: &HeaderMap, body: &Bytes) -> HeaderMap {
    let mut headers = headers.clone();
    if !is_form(&headers) || headers.contains_key("x-csrf-token") {
        return headers;
    }
    let token = std::str::from_utf8(body)
        .ok()
        .and_then(|text| crate::request_text::urlencoded_values(text).ok())
        .and_then(|values| values.get(CSRF_FORM_FIELD).and_then(|v| v.first().cloned()))
        .filter(|token| !token.is_empty());
    if let Some(value) = token.and_then(|token| HeaderValue::from_str(&token).ok()) {
        headers.insert("x-csrf-token", value);
    }
    headers
}

/// The action returned a typed `Err` value. JSON callers receive the ordinary
/// public Result envelope; a browser form must show the error before leaving.
#[derive(Clone)]
pub(super) struct ReturnedError;

/// Public text for a typed error, shared by native and live form receipts.
pub(super) fn returned_error_detail(json: &serde_json::Value) -> String {
    match json.get("err") {
        Some(serde_json::Value::String(message)) => message.clone(),
        Some(value) => value.to_string(),
        None => "Return to the page to see its current state.".to_string(),
    }
}

/// The page a browser form gets for the action's `answer`.
pub(super) async fn page_answer(answer: Response, request: &HeaderMap, public_base: Option<&str>, action: &str) -> Response {
    let status = answer.status();
    let back = back_path(request, public_base);
    let returned_error = answer.extensions().get::<ReturnedError>().is_some() && status.is_success();
    if status.is_success() && status != StatusCode::ACCEPTED && !returned_error {
        return (StatusCode::SEE_OTHER, [(header::LOCATION, back)]).into_response();
    }
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let (heading, detail) = if returned_error {
        let detail = returned_error_detail(&json);
        (format!("{action} returned an error"), detail)
    } else if status == StatusCode::ACCEPTED {
        (format!("{action} is waiting for approval"), format!("Approval {}", text("approval_id")))
    } else {
        (format!("{action} did not run"), refusal_detail(&json, status))
    };
    failure_page(status, &heading, &detail, &back)
}

/// The path of the page the form came from, when `Referer` has this
/// server's own origin (the rule the live endpoint checks `Origin` with);
/// `/` otherwise. Only a path is ever returned, never a host.
fn back_path(request: &HeaderMap, public_base: Option<&str>) -> String {
    let own = super::own_origin::own_origin(request, public_base);
    let referer = super::own_origin::single_header(request, "referer").and_then(|r| reqwest::Url::parse(r).ok());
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

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(), HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn several_ways_to_sign_in_are_offered_and_none_is_chosen() {
        let ways = ["/auth/github/login".to_string(), "/auth/google/login".to_string()];
        for loading_a_page in [true, false] {
            let answer = sign_in_answer(&ways, loading_a_page).expect("a sign-in page");
            assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
            assert!(answer.headers().get(header::LOCATION).is_none());
        }
        // One way: loading a page goes there, a posted form is told where.
        let one = ["/auth/google/login".to_string()];
        let taken = sign_in_answer(&one, true).expect("a redirect");
        assert_eq!(taken.status(), StatusCode::SEE_OTHER);
        assert_eq!(taken.headers().get(header::LOCATION).unwrap(), "/auth/google/login");
        assert_eq!(sign_in_answer(&one, false).expect("a page").status(), StatusCode::UNAUTHORIZED);
        // No identity provider at all: the plain failure page stays.
        assert!(sign_in_answer(&[], true).is_none());
    }

    #[test]
    fn back_goes_only_to_this_servers_own_pages() {
        let back = |referer: &str| back_path(&headers(&[("host", "app.example:8080"), ("referer", referer)]), None);
        assert_eq!(back("http://app.example:8080/board/7?tab=done#top"), "/board/7?tab=done");
        assert_eq!(back("https://app.example:8080"), "/");
        assert_eq!(back("https://evil.example/board"), "/", "another host is never a destination");
        assert_eq!(back("http://app.example:8080//evil.example/x"), "/", "a path read as a host is refused");
        assert_eq!(back("javascript:alert(1)"), "/");
        assert_eq!(back_path(&headers(&[("host", "app.example:8080")]), None), "/");
    }

    #[test]
    fn a_form_carries_its_csrf_token_into_the_header_the_check_reads() {
        let form = headers(&[("content-type", "application/x-www-form-urlencoded")]);
        let moved = with_form_csrf(&form, &Bytes::from_static(b"card=3&corvid_csrf=abc123"));
        assert_eq!(moved.get("x-csrf-token").unwrap(), "abc123");
        let empty = with_form_csrf(&form, &Bytes::from_static(b"card=3&corvid_csrf="));
        assert!(!empty.contains_key("x-csrf-token"), "an empty field leaves the check to refuse");
        let sent = headers(&[("content-type", "application/x-www-form-urlencoded"), ("x-csrf-token", "from-header")]);
        assert_eq!(with_form_csrf(&sent, &Bytes::from_static(b"corvid_csrf=from-field")).get("x-csrf-token").unwrap(), "from-header");
        let json = headers(&[("content-type", "application/json")]);
        assert!(!with_form_csrf(&json, &Bytes::from_static(b"{\"corvid_csrf\":\"x\"}")).contains_key("x-csrf-token"));
    }

    #[tokio::test]
    async fn a_typed_error_is_visible_and_escaped_while_an_ordinary_record_redirects() {
        let request = headers(&[("host", "example.test"), ("referer", "http://example.test/app")]);
        let body = serde_json::json!({ "tag": "err", "err": "Try <again>" });
        let ordinary = axum::Json(body.clone()).into_response();
        assert_eq!(page_answer(ordinary, &request, None, "submit").await.status(), StatusCode::SEE_OTHER);

        let mut error = axum::Json(body).into_response();
        error.extensions_mut().insert(ReturnedError);
        let page = page_answer(error, &request, None, "submit").await;
        assert_eq!(page.status(), StatusCode::OK);
        let html = axum::body::to_bytes(page.into_body(), 4096).await.unwrap();
        let html = std::str::from_utf8(&html).unwrap();
        assert!(html.contains("Try &lt;again&gt;"));
        assert!(html.contains("href=\"/app\""));
    }

    #[test]
    fn only_a_browser_form_asking_for_html_gets_a_page() {
        assert!(wants_page(&headers(&[("content-type", "application/x-www-form-urlencoded"), ("accept", "text/html,application/xhtml+xml")])));
        assert!(!wants_page(&headers(&[("content-type", "application/x-www-form-urlencoded"), ("accept", "application/json")])));
        assert!(!wants_page(&headers(&[("content-type", "application/json"), ("accept", "text/html")])));
    }
}
