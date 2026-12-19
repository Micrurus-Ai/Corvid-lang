//! Browser socket upgrade and the integration point for RT-1 and RT-2.
mod actions;
mod authority;
mod connection;
mod feed;
pub(super) use feed::share_commits;
mod routes;
mod shared;
pub(super) use shared::SharedQueries;
pub(super) use routes::Routes;
pub(super) mod protocol;
pub(super) mod source;

#[cfg(test)]
mod tests;

use super::ServeState;
use axum::extract::{ws::WebSocketUpgrade, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::stream::BoxStream;
use protocol::Delivery;
#[cfg(test)]
use protocol::Row;
use std::sync::Arc;

pub(super) const PATH: &str = corvid_runtime::live_socket::PATH;
const ACTION_PROTOCOL: &str = corvid_runtime::live_socket::ACTION_PROTOCOL;
const PROTOCOL: &str = corvid_runtime::live_socket::PROTOCOL;

pub(super) struct Session {
    source: Box<dyn AuthorizedSource>,
    status: authority::Authority,
    actions: Option<actions::Dispatcher>,
}

/// Each open (including re-open after a role change) resolves a declared path,
/// applies serve's route policy and installs the actor-filtered snapshot and
/// stream at one commit boundary. Dropping the stream closes the handle.
pub(super) trait AuthorizedSource: Send {
    fn open(&mut self, path: &str) -> Result<Subscription, Failure>;
}

pub(super) type Subscription = BoxStream<'static, Result<Delivery, Failure>>;

#[derive(Clone, Copy, Debug)]
pub(super) enum Failure {
    Forbidden,
    InvalidSession,
    Unavailable,
}

use super::own_origin::{own_origin, single_header};

fn same_origin(headers: &HeaderMap, public_base: Option<&str>) -> bool {
    let Some(origin) = single_header(headers, "origin") else {
        return false;
    };
    let expected = own_origin(headers, public_base);
    expected.is_some_and(|url| {
        matches!(url.scheme(), "https" | "http") && origin == url.origin().ascii_serialization()
    })
}

pub(super) async fn upgrade(
    State(state): State<Arc<ServeState>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let base = state
        .auth_context
        .as_ref()
        .and_then(|ctx| ctx.public_base_url.as_deref());
    if !same_origin(&headers, base) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let offered = single_header(&headers, "sec-websocket-protocol").unwrap_or("");
    let protocol = [ACTION_PROTOCOL, PROTOCOL].into_iter()
        .find(|supported| offered.split(',').any(|v| v.trim() == *supported));
    let Some(protocol) = protocol else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if protocol == ACTION_PROTOCOL && headers.contains_key("authorization") {
        return StatusCode::FORBIDDEN.into_response();
    }
    if state.live_routes.is_empty() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    match source::connect(state.clone(), headers, protocol == ACTION_PROTOCOL) {
        Ok(session) => {
            let shutdown = state.live_shutdown.subscribe();
            // Bound incoming envelopes before JSON decoding or action dispatch.
            let ws = if protocol == ACTION_PROTOCOL {
                ws.max_message_size(4 * 1024 * 1024).max_frame_size(4 * 1024 * 1024)
            } else {
                ws
            };
            ws.write_buffer_size(0)
                .protocols([protocol])
                .on_upgrade(move |socket| connection::run(socket, session, shutdown))
        }
        Err(status) => status.into_response(),
    }
}
