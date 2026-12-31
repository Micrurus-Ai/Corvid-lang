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
use super::public_failure::{log_failure, public_failure, rule_to_ask_first};
use super::{browser_asset, route_stream, ServeState};

/// If the dispatch outcome surfaced an `ApprovalQueued` from the
/// runtime, stash the agent name + args under that approval id so
/// `/__approvals/:id/approve` can re-execute the original request.
/// No-op for any other outcome (200 success, 403 deny, 500 error).
///
/// `runtime` is the one the request ran on. What it did before its
/// `approve` was recorded under its record's key
/// (`corvid_runtime::held_record`): the held request names that record, so
/// each approval's run is served it. A request that did not wait for
/// approval, or that joined the approval of the same request already
/// waiting, never needs its record, and it is dropped, never linked.
pub(super) fn capture_pending_invocation_if_queued(
    state: &Arc<ServeState>,
    runtime: &corvid_runtime::Runtime,
    agent: &str,
    args: &[Value],
    outcome: &Result<Value, RunError>,
) {
    let record_key = runtime.held_record().map(|record| record.key().to_string());
    let drop_record = || {
        if let Some(key) = &record_key {
            state.held_requests.drop_record(key);
        }
    };
    let approval_id = match outcome {
        Err(RunError::Interp(e)) => match approval_queued_id(&e.kind) {
            Some(id) => id.to_string(),
            None => return drop_record(),
        },
        // A stream may still be running, and recording; its record is left
        // for the start-up sweep, which removes it once no request names it.
        Ok(Value::Stream(_)) => return,
        _ => return drop_record(),
    };
    let Some(agent) = state.ir.agents.iter().find(|candidate| candidate.name == agent) else {
        say!("corvid serve: approval `{approval_id}` was queued by `{agent}`, which the program does not declare");
        return drop_record();
    };
    // Startup refuses an entry point whose request could not be stored, so
    // a failure here is the store itself; the approval then answers 409
    // when decided, and the log says why.
    // A request asked again joined the approval of the one that waits;
    // that request is held already, with its last failure if it had one,
    // and its own record.
    if state.held_requests.is_held(&approval_id) {
        return drop_record();
    }
    if let Err(error) = state.held_requests.hold(&approval_id, agent, args, record_key.as_deref()) {
        say!("corvid serve: could not hold the request for approval `{approval_id}`: {error}");
        drop_record();
    }
}

/// How a handler's reply becomes public JSON: the encoder follows the
/// handler's declared return type through the program's declarations.
#[derive(Clone)]
pub(super) struct ReplyEncoding {
    pub(super) ty: Type,
    pub(super) types: Arc<Vec<IrType>>,
    /// What a returned `Err` of the handler is answered with.
    pub(super) returned_error: Option<corvid_runtime::action_status::ReturnedErrorStatus>,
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
    let page = state.ir.servers.iter().flat_map(|server| &server.routes).any(|route| route.handler_agent == agent && route.response_kind == RouteResponseKind::Html);
    corvid_runtime::approval_decisions::decided(status, detail, result, page)
}

pub(super) fn reply_encoding(state: &ServeState, agent: &str) -> ReplyEncoding {
    use corvid_runtime::action_status::{cases_in, of_returned_error};
    let ty = state
        .ir
        .agents
        .iter()
        .find(|candidate| candidate.name == agent)
        .map(|candidate| candidate.return_ty.clone())
        .unwrap_or(Type::Unknown);
    let returned_error = of_returned_error(&ty, &cases_in(&state.declared_types)).map(|answered| answered.of_request_to(&state.ir, agent));
    ReplyEncoding { ty, types: state.declared_types.clone(), returned_error }
}

/// Turn the handler's result into the declared HTTP response, or
/// report a queued approval, a denial or a failure to the caller.
/// `page_status` is the refusal a page was returned with
/// (`return status 422 <page>`), when it was. `page_language` is the
/// route's server's `page language:`, written on a page that does not say
/// its own. `fetched_by_a_script` is what the request's headers say
/// (`corvid_runtime::page_part::fetched_by_a_script`): a part of a page a
/// script fetched is sent as it is, and any other is sent as a whole page.
/// `sent` is how the request's input was sent, which a returned refusal's
/// answer says of the fields it names. `stop` is the request's time limit,
/// which a streamed answer is held to item by item.
#[allow(clippy::too_many_arguments)]
pub(super) fn finish(
    outcome: Result<Value, RunError>,
    sent: corvid_public_json::refused_input::Sent,
    page_status: Option<u16>,
    response_kind: RouteResponseKind,
    page_scripts: &browser_asset::PageScripts,
    page_language: Option<&str>,
    fetched_by_a_script: bool,
    reply: ReplyEncoding,
    route: String,
    stop: Option<Arc<corvid_runtime::request_stop::RequestStop>>,
) -> Response {
    match outcome {
        // A Stream-returning handler answers with Server-Sent Events in
        // the one stream protocol (`chunk`, `completed`, `failed`).
        Ok(Value::Stream(stream)) => {
            let stream_ty = reply.ty.clone();
            route_stream::route_stream_response(stream, &stream_ty, reply, route, None, None, None, stop)
        }
        Ok(Value::String(html)) if response_kind == RouteResponseKind::Html => {
            let mut document = html.to_string();
            page_scripts.attach(&mut document, fetched_by_a_script);
            // A value of the look the page declares and Corvid cannot use
            // is not put back to the default: the page is not sent.
            let asked = corvid_runtime::page_part::PageRequest { route: &route, fetched_by_a_script };
            if let Err(why) = browser_asset::with_the_look_it_declares(&mut document, page_language, asked) {
                say!("corvid serve: {route}: {why}");
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("This page could not be shown: {why}.")).into_response();
            }
            // The page's status, by the rule both servers share: a page
            // that moves the browser on is a redirect to a program too,
            // `303` and where to, with the page still its body; a page
            // returned with a refusal is sent with it, and never moves on.
            let answer = match corvid_runtime::page_answer::page_answer(page_status, &document) {
                Ok(answer) => answer,
                Err(why) => {
                    say!("corvid serve: {route}: {why}");
                    return (StatusCode::INTERNAL_SERVER_ERROR, format!("This page could not be shown: {why}.")).into_response();
                }
            };
            let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::OK);
            // The address answers a part to a script and a whole page to a
            // person, so a cache keeps the two apart, as a built server says.
            let vary = (axum::http::header::VARY, axum::http::HeaderValue::from_static(corvid_runtime::page_part::VARY));
            if let Some(location) = answer.location.and_then(|destination| axum::http::HeaderValue::from_str(&destination).ok()) {
                return (status, [(axum::http::header::LOCATION, location), vary], axum::response::Html(document)).into_response();
            }
            // A destination no header can carry leaves the page as it is.
            let status = if status == StatusCode::SEE_OTHER { StatusCode::OK } else { status };
            (status, [vary], axum::response::Html(document)).into_response()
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
            // The one check, and sentence, a built server's runner answers with too.
            if let Some(why) = corvid_runtime::media_answer_mismatch(media.kind(), promised, bytes.as_slice()) {
                return internal_error(corvid_runtime::MEDIA_RESPONSE_FORMAT, &why);
            }
            ([(axum::http::header::CONTENT_TYPE, promised)], bytes.as_slice().to_vec()).into_response()
        }
        Ok(value) => match reply.encode(&value, &reply.ty) {
            // A route or an action that ran and returned a declared error
            // is answered with the status its error type gives, by the one
            // rule every server answers from; the body is the value it
            // returned.
            Ok(body) => {
                let answered = reply.returned_error.as_ref().filter(|_| returned_an_error(&value));
                let status = answered
                    // The case's own status when it names one, read from the
                    // answer as a built server reads it.
                    .and_then(|answered| answered.for_answer(&body))
                    .and_then(|status| StatusCode::from_u16(status).ok())
                    .unwrap_or(StatusCode::OK);
                // A returned `Refused` is answered as a refused input is,
                // by the one writer of refusals, so a caller, a posted form
                // and an assistant each read what they read for their own
                // input.
                if let Some(refused) = answered.and_then(|answered| answered.refused_input(&body, sent)) {
                    let mut answer = super::plain_answers::json_text_answer(status, refused.to_json_text());
                    answer.extensions_mut().insert(AnsweredAsRefusedInput);
                    return answer;
                }
                (status, Json(body)).into_response()
            }
            Err(reason) => internal_error("unencodable_response", &reason),
        },
        Err(RunError::Interp(e)) => {
            if let Some(approval_id) = approval_queued_id(&e.kind) {
                use corvid_runtime::approval_answers::{poll_address, queued};
                return (
                    StatusCode::ACCEPTED,
                    [(axum::http::header::LOCATION, poll_address(approval_id))],
                    Json(queued(approval_id)),
                )
                    .into_response();
            }
            if is_approval_denied(&e.kind) {
                return (StatusCode::FORBIDDEN, Json(corvid_runtime::approval_answers::required())).into_response();
            }
            failure_response(&route, &RunError::Interp(e), &reply.types)
        }
        Err(err) => failure_response(&route, &err, &reply.types),
    }
}

/// On an answer: the handler returned a `Refused`, and the answer is the
/// refusal a refused input gets, not the value it returned.
#[derive(Clone)]
pub(super) struct AnsweredAsRefusedInput;

/// Whether a handler's value is an `Err` it returned, under any mark that
/// says where it came from.
pub(super) fn returned_an_error(value: &Value) -> bool {
    matches!(&*value.ungrounded(), Value::ResultErr(_))
}

/// An ordinary route's failure answer: the public `{error, detail}` body
/// with its status, and the full error in the server log. When a value
/// the program built broke a field's rule, the log also names the line
/// that would answer the caller instead (`rule_to_ask_first`); `types`
/// are the program's.
fn failure_response(route: &str, err: &RunError, types: &[IrType]) -> Response {
    let failure = public_failure(err);
    let full = match rule_to_ask_first(err, types) {
        Some(hint) => format!("{}; {hint}", err.user_facing_detail()),
        None => err.user_facing_detail(),
    };
    log_failure(route, &failure, &full);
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
