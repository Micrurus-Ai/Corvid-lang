//! Dispatch a mutation using the same checked input and authority as its HTTP endpoint.
use corvid_runtime::live_socket;
use crate::serve_cmd::{actions, reply_encoding, request_traces, ServeState};
use axum::body::{to_bytes, Bytes};
use axum::http::{header, HeaderMap, HeaderValue};
use futures::{future::BoxFuture, FutureExt};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

pub(super) const MAX_IN_FLIGHT: usize = live_socket::MOST_CALLS_IN_FLIGHT;
const MAX_BODY: usize = live_socket::MOST_INPUT_BYTES;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Input {
    Json(Written),
    Form(String),
}

/// A call's JSON input as the page wrote it, filled in from the frame's
/// text (`protocol::Request::parse`). The action's reader is handed the
/// text, as it is handed a request's body: a value held in between would
/// lose a number's own text and a key given twice.
#[derive(Debug, Deserialize)]
#[serde(from = "serde::de::IgnoredAny")]
pub(super) struct Written(pub(super) String);

impl From<serde::de::IgnoredAny> for Written {
    fn from(_: serde::de::IgnoredAny) -> Self {
        Self(String::new())
    }
}

pub(super) struct Dispatcher {
    state: Arc<ServeState>,
    headers: HeaderMap,
}

impl Dispatcher {
    pub(super) fn new(state: Arc<ServeState>, upgrade: &HeaderMap) -> Self {
        let mut headers = HeaderMap::new();
        // Headers are from the authenticated upgrade. Never let a frame supply
        // cookies, an actor, a grant, forwarding headers, or an action path.
        for key in [header::COOKIE, header::ORIGIN, header::HOST] {
            for value in upgrade.get_all(&key) {
                headers.append(key.clone(), value.clone());
            }
        }
        Self { state, headers }
    }

    pub(super) fn start(
        &self,
        call: u64,
        name: String,
        input: Input,
        csrf: Option<String>,
    ) -> BoxFuture<'static, Result<String, u16>> {
        let state = self.state.clone();
        let mut headers = self.headers.clone();
        async move {
            let Some(endpoint) = state
                .action_catalog
                .iter()
                .find(|action| action.name == name)
            else {
                let (status, code, detail) = live_socket::UNKNOWN_ACTION;
                return Ok(refusal(call, status, code, detail));
            };
            if matches!(
                reply_encoding(&state, &endpoint.agent).ty,
                corvid_types::Type::Stream(_)
            ) {
                let (status, code, detail) = live_socket::STREAMING_ACTION;
                return Ok(refusal(call, status, code, detail));
            }
            let form = matches!(input, Input::Form(_));
            let (mime, bytes) = match input {
                Input::Json(Written(text)) => ("application/json", Bytes::from(text)),
                Input::Form(body) => ("application/x-www-form-urlencoded", Bytes::from(body)),
            };
            if bytes.len() > MAX_BODY {
                let (status, code, detail) = live_socket::INPUT_TOO_LARGE;
                return Ok(refusal(call, status, code, detail));
            }
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            if let Some(csrf) = csrf {
                let Ok(value) = HeaderValue::from_str(&csrf) else {
                    let (status, code, detail) = live_socket::CSRF_INVALID;
                    return Ok(refusal(call, status, code, detail));
                };
                headers.insert("x-csrf-token", value);
            }
            let response = actions::answer_action(&state, endpoint, &headers, &bytes, "live").await;
            let status = response.status().as_u16();
            let returned_error = form && response.extensions()
                .get::<crate::serve_cmd::browser_form::ReturnedError>().is_some();
            let run = response
                .headers()
                .get(request_traces::RUN_HEADER)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            // If the reply cannot be delivered, close the channel. The action
            // might already have committed, so the client must report ambiguity.
            let bytes = to_bytes(response.into_body(), MAX_BODY)
                .await
                .map_err(|_| live_socket::CLOSE_UNAVAILABLE)?;
            let body = std::str::from_utf8(&bytes).map_err(|_| live_socket::CLOSE_UNAVAILABLE)?;
            let mut reply = json!({"type":"action_result","call":call,"status":status,"body":body,"run":run});
            if returned_error {
                let value = serde_json::from_slice(&bytes).map_err(|_| live_socket::CLOSE_UNAVAILABLE)?;
                reply["form_error"] = crate::serve_cmd::browser_form::returned_error_detail(&value).into();
            }
            Ok(reply.to_string())
        }
        .boxed()
    }
}

pub(super) fn busy(call: u64) -> String {
    let (status, code, detail) = live_socket::TOO_MANY_CALLS;
    refusal(call, status, code, detail)
}

fn refusal(call: u64, status: u16, code: &str, detail: &str) -> String {
    live_socket::action_refusal(call, status, code, detail)
}
