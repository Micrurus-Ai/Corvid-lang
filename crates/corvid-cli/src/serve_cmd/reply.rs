//! Turning what a route returned, or how it failed, into the HTTP answer.

use std::collections::HashMap;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_ast::RouteResponseKind;
use corvid_driver::{InterpErrorKind, RunError, RuntimeError, Value};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;
use corvid_vm::encode_public_json;

use super::plain_answers::internal_error;
use super::public_failure::{log_failure, public_failure};
use super::{browser_asset, moved_on, route_stream, ServeState};

/// If the dispatch outcome surfaced an `ApprovalQueued` from the
/// runtime, stash the agent name + args under that approval id so
/// `/__approvals/:id/approve` can re-execute the original request.
/// No-op for any other outcome (200 success, 403 deny, 500 error).
pub(super) fn capture_pending_invocation_if_queued(
    state: &Arc<ServeState>,
    agent: &str,
    args: &[Value],
    outcome: &Result<Value, RunError>,
) {
    let approval_id = match outcome {
        Err(RunError::Interp(e)) => match approval_queued_id(&e.kind) {
            Some(id) => id.to_string(),
            None => return,
        },
        _ => return,
    };
    let Some(agent) = state.ir.agents.iter().find(|candidate| candidate.name == agent) else {
        eprintln!("corvid serve: approval `{approval_id}` was queued by `{agent}`, which the program does not declare");
        return;
    };
    // Startup refuses an entry point whose request could not be stored, so
    // a failure here is the store itself; the approval then answers 409
    // when decided, and the log says why.
    if let Err(error) = state.held_requests.hold(&approval_id, agent, args) {
        eprintln!("corvid serve: could not hold the request for approval `{approval_id}`: {error}");
    }
}

/// Map a handler outcome to an HTTP response: 200 with HTML, JSON or SSE on success,
/// 202 + `{"approval_id":"..."}` when an `approve` boundary queued
/// (slice `E0-serve-5`), 403 when an `approve` boundary denied (kept
/// for the case where a non-queue approver is wired in — defensive),
/// 500 otherwise.
/// How a handler's reply becomes public JSON: the encoder follows the
/// handler's declared return type through the program's declarations.
#[derive(Clone)]
pub(super) struct ReplyEncoding {
    pub(super) ty: Type,
    pub(super) types: Arc<Vec<IrType>>,
}

impl ReplyEncoding {
    pub(super) fn encode(&self, value: &Value, ty: &Type) -> Result<serde_json::Value, String> {
        let types_by_id: HashMap<DefId, &IrType> = self.types.iter().map(|t| (t.id, t)).collect();
        encode_public_json(value, ty, &types_by_id)
    }
}

/// The answer to an approved request, for the reviewer who approved it:
/// what the request returned, and `result_kind: "page"` beside it when the
/// request was to a route that answers a page, so a reader knows the text
/// is a document and not a sentence.
pub(super) fn approved_answer(state: &ServeState, agent: &str, status: &str, detail: Option<String>, result: serde_json::Value) -> serde_json::Value {
    let mut answer = serde_json::json!({ "status": status, "result": result });
    if let Some(detail) = detail {
        answer["detail"] = serde_json::json!(detail);
    }
    let page = state.ir.servers.iter().flat_map(|server| &server.routes).any(|route| route.handler_agent == agent && route.response_kind == RouteResponseKind::Html);
    if page {
        answer["result_kind"] = serde_json::json!("page");
    }
    answer
}

pub(super) fn reply_encoding(state: &ServeState, agent: &str) -> ReplyEncoding {
    let ty = state
        .ir
        .agents
        .iter()
        .find(|candidate| candidate.name == agent)
        .map(|candidate| candidate.return_ty.clone())
        .unwrap_or(Type::Unknown);
    ReplyEncoding { ty, types: state.declared_types.clone() }
}

pub(super) fn finish(
    outcome: Result<Value, RunError>,
    response_kind: RouteResponseKind,
    page_scripts: &browser_asset::PageScripts,
    reply: ReplyEncoding,
    route: String,
) -> Response {
    match outcome {
        // A Stream-returning handler answers with Server-Sent Events in
        // the one stream protocol (`chunk`, `completed`, `failed`).
        Ok(Value::Stream(stream)) => {
            let stream_ty = reply.ty.clone();
            route_stream::route_stream_response(stream, &stream_ty, reply, route)
        }
        Ok(Value::String(html)) if response_kind == RouteResponseKind::Html => {
            let mut document = html.to_string();
            page_scripts.attach(&mut document);
            // A value of the look the page declares and Corvid cannot use
            // is not put back to the default: the page is not sent.
            if let Err(why) = browser_asset::with_the_look_it_declares(&mut document) {
                eprintln!("corvid serve: {route}: {why}");
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("This page could not be shown: {why}.")).into_response();
            }
            // A page that moves the browser on is a redirect to a program
            // too: `303` and where to, with the page still its body.
            if let Some(destination) = moved_on::destination(&document) {
                if let Ok(location) = axum::http::HeaderValue::from_str(&destination) {
                    return (StatusCode::SEE_OTHER, [(axum::http::header::LOCATION, location)], axum::response::Html(document)).into_response();
                }
            }
            axum::response::Html(document).into_response()
        }
        // `-> audio mp3`, `-> image png` (routes with media MR-1): the raw
        // bytes with the format's media type, after checking they are that
        // format, so a route never sends something other than it promises.
        Ok(value) if matches!(response_kind, RouteResponseKind::Media(_)) => {
            let RouteResponseKind::Media(media) = response_kind else { unreachable!("matched above") };
            let promised = media.format().media_type;
            let Value::Bytes(bytes) = value else {
                return internal_error("media_response_not_bytes", &format!("the route answers `{promised}` and its body gave a {}", value.type_name()));
            };
            let found = match media.kind() {
                corvid_ast::MediaKind::Audio => corvid_runtime::audio_media_type(bytes.as_slice()),
                corvid_ast::MediaKind::Image => corvid_runtime::image_media_type(bytes.as_slice()),
            };
            if found != Some(promised) {
                let what = found.map_or_else(|| format!("bytes that are not {}", media.kind().word()), |found| format!("`{found}`"));
                return internal_error("media_response_format", &format!("the route answers `{promised}` and its body gave {what}"));
            }
            ([(axum::http::header::CONTENT_TYPE, promised)], bytes.as_slice().to_vec()).into_response()
        }
        Ok(value) => match reply.encode(&value, &reply.ty) {
            Ok(body) => (StatusCode::OK, Json(body)).into_response(),
            Err(reason) => internal_error("unencodable_response", &reason),
        },
        Err(RunError::Interp(e)) => {
            if let Some(approval_id) = approval_queued_id(&e.kind) {
                let approval_id = approval_id.to_string();
                return (
                    StatusCode::ACCEPTED,
                    [(
                        axum::http::header::LOCATION,
                        format!("/__approvals/{approval_id}"),
                    )],
                    Json(serde_json::json!({
                        "approval_id": approval_id,
                        "status": "pending",
                        "poll": format!("/__approvals/{approval_id}"),
                        "detail": "this write is approval-gated; a pending approval has been queued. Poll the `poll` URL for the decision.",
                    })),
                )
                    .into_response();
            }
            if is_approval_denied(&e.kind) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "approval_required",
                        "detail": "this write is approval-gated and the approver denied it.",
                    })),
                )
                    .into_response();
            }
            failure_response(&route, &RunError::Interp(e))
        }
        Err(err) => failure_response(&route, &err),
    }
}

/// An ordinary route's failure answer: the public `{error, detail}` body
/// with its status, and the full error in the server log.
fn failure_response(route: &str, err: &RunError) -> Response {
    let failure = public_failure(err);
    log_failure(route, &failure, &err.user_facing_detail());
    let status = StatusCode::from_u16(failure.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(failure.body())).into_response()
}

/// If the interpreter error carries an `ApprovalQueued` from the
/// runtime, return the approval id so `finish` can answer 202.
pub(super) fn approval_queued_id(kind: &InterpErrorKind) -> Option<&str> {
    match kind {
        InterpErrorKind::Runtime(RuntimeError::ApprovalQueued { approval_id }) => {
            Some(approval_id.as_str())
        }
        _ => None,
    }
}

/// An `approve` boundary denial — either the interpreter's own
/// `ApprovalDenied` or the corvid-runtime approver's `ApprovalDenied`
/// (a deny bubbles up through the runtime boundary as the latter).
fn is_approval_denied(kind: &InterpErrorKind) -> bool {
    matches!(kind, InterpErrorKind::ApprovalDenied(_))
        || matches!(
            kind,
            InterpErrorKind::Runtime(RuntimeError::ApprovalDenied { .. })
        )
}
