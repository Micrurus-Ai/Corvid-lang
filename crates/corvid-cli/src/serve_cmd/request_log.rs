//! Each request's id, on its answer and in its log line.
//!
//! Every answer `corvid serve` gives carries `x-corvid-request-id`
//! (`corvid_runtime::answer_headers::REQUEST_ID`), as a built server's
//! does, and the line `--access-log` writes for the request carries the
//! same id, so an operator can find the line for an answer a client saw
//! (docs/proposals/the-two-servers-send-the-same-headers.md). The id is
//! made by `corvid_runtime::request_id`.

use axum::extract::{MatchedPath, Request};
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;
use corvid_runtime::answer_headers::REQUEST_ID;

/// Name the request, answer it, and put its id on the answer. With
/// `access_log`, also write the request's line to standard error: its id,
/// method, the route's pattern (never the path or query a person sent),
/// status and how long it took.
pub(super) async fn name_the_request(access_log: bool, request: Request, next: Next) -> Response {
    use std::io::Write;
    let id = corvid_runtime::request_id::next();
    let started = std::time::Instant::now();
    let method = request.method().clone();
    let route = request.extensions().get::<MatchedPath>().cloned();
    let mut response = next.run(request).await;
    if access_log {
        let _ = writeln!(std::io::stderr().lock(), "{}", line(&id, method.as_str(), route.as_ref().map(MatchedPath::as_str), response.status().as_u16(), started.elapsed().as_millis() as u64));
    }
    named(&mut response, &id);
    response
}

/// Put the request's id on its answer.
fn named(response: &mut Response, id: &str) {
    if let Ok(value) = HeaderValue::from_str(id) {
        response.headers_mut().insert(REQUEST_ID, value);
    }
}

/// The access log's line for one request.
fn line(id: &str, method: &str, route: Option<&str>, status: u16, elapsed_ms: u64) -> serde_json::Value {
    serde_json::json!({
        "event": "http_request",
        "request_id": id,
        "method": method,
        "route": route,
        "status": status,
        "elapsed_ms": elapsed_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;

    #[test]
    fn an_answer_and_its_log_line_carry_the_same_id() {
        let id = corvid_runtime::request_id::next();
        let mut answer = axum::http::StatusCode::OK.into_response();
        named(&mut answer, &id);
        let said = line(&id, "GET", Some("/orders/:id"), 200, 3);
        assert_eq!(answer.headers().get("x-corvid-request-id").and_then(|value| value.to_str().ok()), said["request_id"].as_str());
        assert!(corvid_runtime::request_id::well_formed(said["request_id"].as_str().unwrap()), "{said}");
        assert_eq!((&said["event"], &said["route"], &said["status"]), (&serde_json::json!("http_request"), &serde_json::json!("/orders/:id"), &serde_json::json!(200)));
    }
}
