//! Stopping a run whose request is past its declared time limit
//! (`docs/proposals/a-request-time-limit-is-declared.md`).
//!
//! The limit is a hard stop: the program ends between two steps, and
//! nothing in it runs afterwards. The stop is an error no program can
//! take (`InterpErrorKind::RequestTimeLimit` is never an outage), raised:
//!
//! - between two statements, and before a lambda's body
//!   ([`between_steps`]), for work that never waits;
//! - in the place of a call to the world outside that has not answered
//!   ([`before_the_limit`]), so an open `atomic` block is
//!   rolled back, and recorded as rolled back, on the way out;
//! - around the whole run ([`within_its_limit`]), for a wait anywhere
//!   else, whose work is dropped where it stands. A transaction dropped
//!   open is never committed.

use crate::errors::{InterpError, InterpErrorKind};
use corvid_ast::Span;
use corvid_runtime::request_stop::RequestStop;
use corvid_runtime::{Runtime, RuntimeError};
use std::future::Future;

/// The error a run past its limit ends with.
pub fn out_of_time(stop: &RequestStop, span: Span) -> InterpError {
    InterpError::new(InterpErrorKind::RequestTimeLimit { seconds: stop.seconds() }, span)
}

/// Run `body`, the run's own code, held to the limit of the request
/// `runtime` serves, if it has one. A body that ended past the limit is
/// late however it ended, since its caller has been told so, with one
/// exception: a request that reached an `approve` is waiting for a person,
/// whose approval is already asked for.
pub(super) async fn within_its_limit<T>(runtime: &Runtime, body: impl Future<Output = Result<T, InterpError>>) -> Result<T, InterpError> {
    let Some(stop) = runtime.request_stop() else { return body.await };
    let ended = stop.in_time(body).await;
    let waits_for_a_person = matches!(&ended, Some(Err(InterpError { kind: InterpErrorKind::Runtime(RuntimeError::ApprovalQueued { .. }), .. })));
    match ended {
        Some(ended) if waits_for_a_person || !stop.is_late() => ended,
        _ => Err(out_of_time(stop, Span::new(0, 0))),
    }
}

/// Between two steps of a run on `runtime`: stops a run past its limit, and
/// lets a run that has worked for a while give way. Nothing for a run with
/// no limit.
pub(super) async fn between_steps(runtime: &Runtime, span: Span) -> Result<(), InterpError> {
    let Some(stop) = runtime.request_stop() else { return Ok(()) };
    if stop.is_late() {
        return Err(out_of_time(stop, span));
    }
    stop.gives_way().await;
    Ok(())
}

/// What `call`, a call to the world outside, answers, or the stop when the
/// run's limit comes first.
pub(super) async fn before_the_limit<T>(runtime: &Runtime, span: Span, call: impl Future<Output = Result<T, InterpError>>) -> Result<T, InterpError> {
    match runtime.request_stop() {
        Some(stop) => stop.in_time(call).await.unwrap_or_else(|| Err(out_of_time(stop, span))),
        None => call.await,
    }
}
