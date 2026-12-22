//! A path with a trailing or doubled slash reaches no route unless a route
//! declares one there.
//!
//! The router `corvid serve` uses binds an empty segment to a path
//! parameter, so `/__approvals//approve` would reach the approval route
//! with an empty id, and `GET` there would be answered `405`. By
//! `corvid_runtime::route_path`, the rule a built server follows too, an
//! empty segment reaches no parameter, so such a path is answered `404`
//! here, before the router sees it, unless a declared route takes it.

use std::sync::Arc;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use corvid_runtime::route_path;

/// Answer `404` for a path with an empty segment that no declared route
/// (`declared`, as the program writes them) reaches.
pub(super) async fn refuse(declared: Arc<Vec<String>>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    if route_path::has_empty_segment(path) && !declared.iter().any(|pattern| route_path::reaches(pattern, path).is_some()) {
        return super::plain_answers::no_route_answers();
    }
    next.run(request).await
}
