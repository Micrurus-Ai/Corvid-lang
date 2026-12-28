//! Whether a cache may keep an answer of `corvid serve`, and whether it is
//! compressed (docs/proposals/the-two-servers-send-the-same-headers.md).
//!
//! Both are decided by `corvid_runtime::answer_headers`, the rule a built
//! server follows too; this file keeps no rule of its own. It reads what
//! the rule asks about (whether the request carries a sign-in, whether the
//! answer is one of the server's fixed files, the answer's type) and puts
//! the decision on the response, with the same compression layer, set up
//! the same way, as the server `corvid build` writes.

use axum::extract::Request;
use axum::http::{header, Extensions, HeaderMap, HeaderValue, StatusCode, Version};
use axum::middleware::Next;
use axum::response::Response;
use axum::Router;
use corvid_runtime::answer_headers::{self as rule, Made};
use corvid_runtime::route_policy::SESSION_COOKIE;
use tower_http::compression::predicate::{Predicate, SizeAbove};
use tower_http::compression::CompressionLayer;

/// Marks an answer that is one of the server's fixed files, the same bytes
/// for everyone: an asset, the page script, Corvid's look, the icon
/// (`Made::AFixedFile`).
#[derive(Clone, Copy)]
pub(super) struct FixedFile;

/// Marks an answer that is one person's (`rule::is_private`), which is
/// never compressed.
#[derive(Clone, Copy)]
struct PrivateAnswer;

/// `app`, with every answer's cache rule and compression decided by the
/// shared rule.
pub(super) fn decided<S: Clone + Send + Sync + 'static>(app: Router<S>) -> Router<S> {
    app.layer(axum::middleware::from_fn(decide))
        .layer(CompressionLayer::new().compress_when(SizeAbove::new(rule::SMALLEST_COMPRESSED).and(compresses_answer)))
}

/// Whether `request` carries a sign-in (`rule::carries_sign_in`): an
/// `Authorization` header or the session cookie, whether or not the
/// session is still good.
fn carries_sign_in(request: &HeaderMap) -> bool {
    let cookies: Vec<&str> = request.get_all(header::COOKIE).iter().filter_map(|value| value.to_str().ok()).collect();
    rule::carries_sign_in(request.contains_key(header::AUTHORIZATION), &cookies, SESSION_COOKIE)
}

/// Decide the headers of every answer: one the program made for a caller
/// who carries a sign-in is kept by no cache and never compressed; a fixed
/// file keeps its own policy.
async fn decide(request: Request, next: Next) -> Response {
    let signed_in = carries_sign_in(request.headers());
    marked(next.run(request).await, signed_in)
}

/// `response`, marked private when the rule says it is one person's.
fn marked(mut response: Response, signed_in: bool) -> Response {
    let made = if response.extensions().get::<FixedFile>().is_some() { Made::AFixedFile { needs_sign_in: false } } else { Made::ByTheProgram };
    if rule::is_private(made, signed_in) {
        // A cache rule the answer already carries stays as written.
        if !response.headers().contains_key(header::CACHE_CONTROL) {
            response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(rule::PRIVATE));
        }
        response.extensions_mut().insert(PrivateAnswer);
    }
    response
}

/// Whether the compression layer compresses an answer: by
/// `rule::compresses`, from its privacy and its type.
fn compresses_answer(_: StatusCode, _: Version, headers: &HeaderMap, extensions: &Extensions) -> bool {
    let content_type = headers.get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("");
    rule::compresses(extensions.get::<PrivateAnswer>().is_some(), content_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::{Html, IntoResponse};

    fn request(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(), HeaderValue::from_str(value).unwrap());
        }
        map
    }

    fn cache_rule(response: &Response) -> Option<&str> {
        response.headers().get(header::CACHE_CONTROL).and_then(|value| value.to_str().ok())
    }

    fn compressed(response: &Response) -> bool {
        compresses_answer(response.status(), Version::HTTP_11, response.headers(), response.extensions())
    }

    #[test]
    fn a_request_carries_a_sign_in_by_its_session_cookie_or_its_authorization() {
        assert!(carries_sign_in(&request(&[("cookie", "theme=dark; corvid_session=abc")])));
        assert!(carries_sign_in(&request(&[("cookie", "theme=dark"), ("cookie", "corvid_session=abc")])));
        assert!(carries_sign_in(&request(&[("authorization", "Bearer abc")])));
        assert!(!carries_sign_in(&request(&[("cookie", "theme=dark; corvid_csrf=abc")])));
        assert!(!carries_sign_in(&request(&[("cookie", "corvid_session=")])), "a cookie with no value signs nobody in");
        assert!(!carries_sign_in(&request(&[])));
    }

    #[test]
    fn a_signed_in_callers_page_is_kept_by_no_cache_and_is_not_compressed() {
        let page = marked(Html("<p>Your orders</p>").into_response(), true);
        assert_eq!(cache_rule(&page), Some("private, no-store"));
        assert!(!compressed(&page));
        // The same page for a caller who is not signed in.
        let public = marked(Html("<p>Sign in</p>").into_response(), false);
        assert_eq!(cache_rule(&public), None);
        assert!(compressed(&public));
    }

    #[test]
    fn a_fixed_file_keeps_its_own_cache_rule_and_is_compressed_whoever_asks() {
        let mut script = ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], "export {}").into_response();
        script.extensions_mut().insert(FixedFile);
        let script = marked(script, true);
        assert_eq!(cache_rule(&script), Some("no-cache"));
        assert!(compressed(&script));
    }

    #[test]
    fn a_cache_rule_the_answer_already_carries_stays_and_the_answer_is_still_not_compressed() {
        let own = ([(header::CACHE_CONTROL, "max-age=60")], Html("<p>Prices</p>")).into_response();
        let own = marked(own, true);
        assert_eq!(cache_rule(&own), Some("max-age=60"));
        assert!(!compressed(&own), "it is still one person's answer");
    }

    #[test]
    fn a_stream_and_an_image_are_never_compressed() {
        for kind in ["text/event-stream", "image/png"] {
            let answer = marked(([(header::CONTENT_TYPE, kind)], "data").into_response(), false);
            assert!(!compressed(&answer), "{kind}");
        }
    }
}
