//! Dispatch a mutation using the same checked input and authority as its HTTP endpoint.
use corvid_runtime::live_socket;
use crate::serve_cmd::{actions, reply_encoding, request_traces, ServeState};
use axum::body::{to_bytes, Bytes};
use axum::http::{header, HeaderMap, HeaderValue};
use futures::{future::BoxFuture, FutureExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) const MAX_IN_FLIGHT: usize = 32;
const MAX_BODY: usize = 2 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Input {
    Json(Value),
    Form(String),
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
                return Ok(refusal(call, 404, "unknown_action", "No such action."));
            };
            if matches!(
                reply_encoding(&state, &endpoint.agent).ty,
                corvid_types::Type::Stream(_)
            ) {
                return Ok(refusal(
                    call,
                    400,
                    "streaming_action",
                    "Read this action through its streaming endpoint.",
                ));
            }
            let form = matches!(input, Input::Form(_));
            let (mime, bytes) = match input {
                Input::Json(value) => ("application/json", Bytes::from(value.to_string())),
                Input::Form(body) => ("application/x-www-form-urlencoded", Bytes::from(body)),
            };
            if bytes.len() > MAX_BODY {
                return Ok(refusal(
                    call,
                    413,
                    "input_too_large",
                    "The action input is too large.",
                ));
            }
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            if let Some(csrf) = csrf {
                let Ok(value) = HeaderValue::from_str(&csrf) else {
                    return Ok(refusal(call, 403, "csrf_invalid", "Invalid CSRF token."));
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
    refusal(
        call,
        429,
        "too_many_calls",
        "Wait for an outstanding action to finish.",
    )
}

fn refusal(call: u64, status: u16, code: &str, detail: &str) -> String {
    let body = json!({"error":code,"detail":detail}).to_string();
    json!({"type":"action_result","call":call,"status":status,"body":body,"run":null}).to_string()
}
