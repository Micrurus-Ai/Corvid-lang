//! A body too large to read is taken, and dropped, before its `413` is
//! sent, as a built server does (`build/server_render.rs`, `drain`).
//!
//! A route reads its body through axum's extractors, whose limit is
//! `REQUEST_BODY_LIMIT_BYTES`; past it, the extractor answers `413` and drops
//! the body with the rest still arriving. The connection is then closed
//! under the client: its next write fails, and on Windows the close is a
//! reset that can throw the `413` away before the client reads it
//! (`tests/a_body_too_large_is_answered_not_cut_off.rs`).
//!
//! So a request that declares a body over the limit, and no larger than
//! `REFUSED_BODY_DRAIN_BYTES`, has its body read here and handed on to the
//! route. When the route answers `413`, what is still arriving is taken and
//! dropped, up to `REFUSED_BODY_DRAIN_BYTES` in all and for at most
//! `REFUSED_BODY_DRAIN_MILLIS`, and the route's answer is sent after,
//! unchanged. A body declared larger than that is answered at once, as the
//! built server answers one.

use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use corvid_driver::request_limits::{REFUSED_BODY_DRAIN_BYTES, REFUSED_BODY_DRAIN_MILLIS, REQUEST_BODY_LIMIT_BYTES};
use tokio_stream::StreamExt;

/// The layer: see the module's account.
pub(super) async fn take_before_refusing(request: Request, next: Next) -> Response {
    let declared = request
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.parse::<usize>().ok())
        .unwrap_or(0);
    if declared <= REQUEST_BODY_LIMIT_BYTES || declared > REFUSED_BODY_DRAIN_BYTES {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    let (sender, receiver) = tokio::sync::mpsc::channel::<Result<Bytes, axum::Error>>(4);
    // Hands each piece to the route while it reads; once the route stops
    // reading, takes and drops the rest, up to the bound.
    let reading = tokio::spawn(async move {
        let mut stream = body.into_data_stream();
        let mut route = Some(sender);
        let mut taken = 0usize;
        while let Some(piece) = stream.next().await {
            let Ok(piece) = piece else { break };
            taken += piece.len();
            if let Some(to_route) = &route {
                if to_route.send(Ok(piece)).await.is_err() {
                    route = None;
                }
            }
            if route.is_none() && taken > REFUSED_BODY_DRAIN_BYTES {
                break;
            }
        }
    });
    let body = Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(receiver));
    let answer = next.run(Request::from_parts(parts, body)).await;
    if answer.status() == axum::http::StatusCode::PAYLOAD_TOO_LARGE {
        let abort = reading.abort_handle();
        if tokio::time::timeout(Duration::from_millis(REFUSED_BODY_DRAIN_MILLIS), reading).await.is_err() {
            abort.abort();
        }
    }
    answer
}
