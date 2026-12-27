//! The line `corvid serve --access-log` writes for each request.

use axum::response::Response;

pub(super) async fn log_request(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use std::io::Write;
    let started = std::time::Instant::now();
    let method = req.method().clone();
    let route = req.extensions().get::<axum::extract::MatchedPath>().cloned();
    let response = next.run(req).await;
    let record = serde_json::json!({
        "event": "http_request",
        "method": method.as_str(),
        "route": route.as_ref().map(|path| path.as_str()),
        "status": response.status().as_u16(),
        "elapsed_ms": started.elapsed().as_millis() as u64,
    });
    let _ = writeln!(std::io::stderr().lock(), "{record}");
    response
}
