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
//! - a page saying it was sent for approval, with a link to where it
//!   stands, when the action is waiting for one. A form posted to a route
//!   that waits is shown the same page ([`failures_as_pages`]).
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
//!
//! What is answered, and every page, is `corvid_runtime::browser_answers`,
//! which every Corvid server uses. This file reads the request's headers
//! for it and builds the response.

use axum::body::Bytes;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use corvid_runtime::browser_answers::{self, BrowserAnswer};
use corvid_types::action_input::CSRF_FORM_FIELD;

/// One header of the request, as text.
fn text<'a>(headers: &'a HeaderMap, name: header::HeaderName) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// True for a form a browser posted and expects a page back from.
pub(super) fn wants_page(headers: &HeaderMap) -> bool {
    is_form(headers) && accepts_page(headers)
}

/// True when the request lists `text/html` in `Accept`: a person's
/// browser loading a page or submitting a form. `*/*`, which `fetch` and
/// command-line clients send, does not count.
pub(super) fn accepts_page(headers: &HeaderMap) -> bool {
    browser_answers::accepts_page(text(headers, header::ACCEPT))
}

/// The mark on the answer of a route that reads a form: the route's record
/// and the form as it was posted, so [`failures_as_pages`] can bring a
/// refused form back holding what was typed, as an action's form comes
/// back, and name a form sent for approval as its page names it.
#[derive(Clone)]
pub(super) struct PostedRouteForm {
    pub(super) record: corvid_types::Type,
    pub(super) posted: Bytes,
}

/// A browser's answer as a response.
fn response(answer: BrowserAnswer) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    match (answer.location, answer.page) {
        (Some(location), _) => (status, [(header::LOCATION, location)]).into_response(),
        (None, Some(page)) => (status, Html(page)).into_response(),
        (None, None) => status.into_response(),
    }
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
    let path = request.uri().path_and_query().map_or_else(|| request.uri().path().to_string(), |p| p.as_str().to_string());
    // The address a form was posted to, its query with it, which a form
    // drawn again posts to.
    let target = format!("{} {path}", request.method());
    let answer = next.run(request).await;
    let status = answer.status();
    let is_json = browser_answers::is_json(text(answer.headers(), header::CONTENT_TYPE));
    // A route's form that waits for approval is shown the page an action's
    // form is; its `202` is read here too.
    let route_form_waits = status == StatusCode::ACCEPTED && is_form(&asked) && answer.extensions().get::<PostedRouteForm>().is_some();
    if !(status.is_client_error() || status.is_server_error() || route_form_waits) || !is_json {
        return answer;
    }
    let (parts, body) = answer.into_parts();
    let body = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    let base = state.auth_context.as_ref().and_then(|ctx| ctx.public_base_url.as_deref());
    let single = |name: &str| super::own_origin::single_header(&asked, name);
    let types = || -> std::collections::HashMap<_, _> { state.ir.types.iter().map(|declared| (declared.id, declared)).collect() };
    if route_form_waits {
        let posted = parts.extensions.get::<PostedRouteForm>().expect("checked above");
        let name = corvid_runtime::refused_form::route_form_name(&state.ir.forms, &target, &posted.record, std::str::from_utf8(&posted.posted).unwrap_or(""), &types());
        let back = posted_back(&asked, base, &path, &posted.posted);
        return match browser_answers::route_form(status.as_u16(), &json, &name, back) {
            Some(answer) => keeping_headers(response(answer), &parts.headers),
            None => Response::from_parts(parts, axum::body::Body::from(body)),
        };
    }
    // A browser's form a route refused comes back holding what was typed,
    // drawn by the one answer a built server draws too.
    if let (Some(refused), true) = (parts.extensions.get::<PostedRouteForm>(), is_form(&asked) && status == StatusCode::BAD_REQUEST) {
        let back = posted_back(&asked, base, &path, &refused.posted);
        let drawn = std::str::from_utf8(&refused.posted)
            .ok()
            // The program's forms say what the button of this one said.
            .and_then(|posted| corvid_runtime::refused_form::refused_route_form_page_among(&state.ir.forms, &target, &refused.record, posted, &json, &back, &types()));
        if let Some(mut form) = drawn {
            // The form drawn again is sent and checked as the one it replaces.
            state.page_scripts.attach_forms_script(&mut form);
            return keeping_headers((status, Html(form)).into_response(), &parts.headers);
        }
    }
    let request = browser_answers::Asked { loading_a_page, referer: single("referer"), host: single("host"), path: Some(&path), ..Default::default() };
    let next = browser_answers::return_after_sign_in(&request, base);
    // Nobody is signed in: the answer is where to sign in, not a dead end.
    if status == StatusCode::UNAUTHORIZED {
        if let Some(answer) = state.auth_context.as_ref().and_then(|ctx| browser_answers::sign_in(&ctx.sign_in_ways(), loading_a_page, next.as_deref())) {
            return response(answer);
        }
    }
    let back = browser_answers::way_back(&request, base);
    let ways = ways_to_sign_in(&state);
    let page = (status, Html(browser_answers::failure_page(status.as_u16(), &json, loading_a_page, &ways, back.as_deref(), next.as_deref()))).into_response();
    keeping_headers(page, &parts.headers)
}

/// `page`, with the headers the answer it replaces carried besides its body
/// (a cookie, a trace id, where to read an approval), as a built server
/// keeps them.
fn keeping_headers(mut page: Response, headers: &HeaderMap) -> Response {
    // Where the page itself sends the browser wins over where the answer
    // it replaces pointed.
    let sends_elsewhere = page.headers().contains_key(header::LOCATION);
    for (name, value) in headers {
        if name != header::CONTENT_TYPE && name != header::CONTENT_LENGTH && !(sends_elsewhere && name == header::LOCATION) {
            page.headers_mut().append(name.clone(), value.clone());
        }
    }
    page
}

/// The ways to sign in to the served program, or none when it signs
/// nobody in.
pub(super) fn ways_to_sign_in(state: &super::ServeState) -> Vec<String> {
    state.auth_context.as_ref().map(|ctx| ctx.sign_in_ways()).unwrap_or_default()
}

fn is_form(headers: &HeaderMap) -> bool {
    browser_answers::is_form(text(headers, header::CONTENT_TYPE))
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
    browser_answers::returned_error_detail(json)
}

/// The page a browser form gets for the action's `answer`.
/// `facts` is what the program declares about the action and who asks.
/// `back` is the page the form came from ([`posted_back`]).
pub(super) async fn page_answer(
    answer: Response,
    back: String,
    action: &str,
    facts: &browser_answers::ActionFacts<'_>,
) -> Response {
    let status = answer.status().as_u16();
    let returned_error = answer.extensions().get::<ReturnedError>().is_some();
    // The body is read only when a page will show it.
    let shows_a_page = !(200..300).contains(&status) || status == 202 || returned_error;
    let (parts, body) = answer.into_parts();
    let json = if shows_a_page {
        let body = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::Null
    };
    // What the action's answer carried besides its body stays on the page:
    // where to read an approval it waits for, the run it names.
    keeping_headers(response(browser_answers::action_form(status, || json, returned_error, action, back, facts)), &parts.headers)
}

/// The path of the page a posted form came from
/// (`browser_answers::back_of`): the page `Referer` names when it has this
/// server's own origin (the rule the live endpoint checks `Origin` with),
/// or, for a form drawn again after a refusal, the page it says it first
/// came from; `/` otherwise. `path` is the address the form was posted to
/// and `posted` the form as it was sent. Only a path is ever returned,
/// never a host.
pub(super) fn posted_back(request: &HeaderMap, public_base: Option<&str>, path: &str, posted: &[u8]) -> String {
    let single = |name: &str| super::own_origin::single_header(request, name);
    let asked = browser_answers::Asked { referer: single("referer"), host: single("host"), path: Some(path), posted: std::str::from_utf8(posted).ok(), ..Default::default() };
    browser_answers::back_of(&asked, public_base)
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
        let none = browser_answers::ActionFacts::default();
        let back = || posted_back(&request, None, "/actions/submit", b"");
        assert_eq!(back(), "/app");
        assert_eq!(page_answer(ordinary, back(), "submit", &none).await.status(), StatusCode::SEE_OTHER);

        let mut error = (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(body)).into_response();
        error.extensions_mut().insert(ReturnedError);
        let page = page_answer(error, back(), "submit", &none).await;
        assert_eq!(page.status(), StatusCode::UNPROCESSABLE_ENTITY, "the page carries the status the action answered");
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
