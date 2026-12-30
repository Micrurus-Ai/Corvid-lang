//! A route that returns `Stream<T>` answers with Server-Sent Events in
//! the one stream protocol both tiers read
//! (`docs/proposals/stream-failures.md`, part 2):
//!
//! | event       | data                                   | when                |
//! | ----------- | -------------------------------------- | ------------------- |
//! | `chunk`     | the item's public JSON                 | each item           |
//! | `completed` | `null`                                 | the stream ended    |
//! | `failed`    | `{"error": code, "detail": sentence}`  | a terminal failure  |
//!
//! A `Result` item travels inside `chunk` (`{"tag":"err","err":...}`), so
//! a typed `Err` the program handles is a value in the same loop as `Ok`,
//! never a transport failure. `failed` is reserved for a stop the program
//! did not turn into a value, and its data is the same public answer an
//! ordinary route's error body gives ([`super::public_failure`]). A body
//! that ends with neither terminal event is a lost connection, which the
//! client reports as an interrupted stream.

use axum::response::sse::Event;
use axum::response::{IntoResponse, Response, Sse};
use std::sync::Arc;

use corvid_runtime::activity::StreamEnded;
use corvid_runtime::request_stop::RequestStop;
use corvid_runtime::run_progress::RunProgress;
use corvid_types::Type;
use corvid_vm::StreamValue;

use super::public_failure::{log_failure, public_failure, unencodable_item, PublicFailure};
use super::ReplyEncoding;
use corvid_driver::RunError;

/// The SSE event names, shared with a built server's route runner
/// (`corvid_runtime::route_stream_events`).
pub(super) use corvid_runtime::route_stream_events::{CHUNK, COMPLETED, FAILED};

/// Told once how a stream ended and how many items it sent: an action's
/// call, whose record is written then.
pub(super) type OnStreamEnd = Box<dyn FnOnce(StreamEnded, u64) + Send>;

/// Told each item as it is sent, as the public JSON its `chunk` event
/// carries: a run, which keeps its items for its result.
pub(super) type OnStreamItem = Box<dyn FnMut(&serde_json::Value) + Send>;

/// Answer a `Stream<T>` route: flush each item the moment it arrives.
/// `on_item` hears each item as it is sent. `on_end` hears how the stream
/// ended as its last event is sent, or, when the caller goes away first, as
/// the stream is dropped. `run` is the run the stream belongs to, if any:
/// when its person cancelled it, the stop that ends the stream is logged as
/// their stop, never as a failure. `stop` is the request's time limit, if
/// it has one: a wait for an item, the first included, that passes it ends
/// the stream with `failed`, since the answer's status is already sent.
pub(super) fn route_stream_response(
    stream: StreamValue,
    stream_ty: &Type,
    reply: ReplyEncoding,
    route: String,
    mut on_item: Option<OnStreamItem>,
    on_end: Option<OnStreamEnd>,
    run: Option<Arc<RunProgress>>,
    stop: Option<Arc<RequestStop>>,
) -> Response {
    let item_ty = match stream_ty {
        Type::Stream(item) => (**item).clone(),
        other => other.clone(),
    };
    let events = async_stream::stream! {
        let mut ending = Ending { on_end, sent: 0 };
        loop {
            match next_in_time(&stream, stop.as_deref()).await {
                Some(Ok(item)) => match reply.encode(&item, &item_ty) {
                    Ok(payload) => {
                        if let Some(on_item) = on_item.as_mut() {
                            on_item(&payload);
                        }
                        ending.sent += 1;
                        if let Some(stop) = &stop {
                            stop.item_sent();
                        }
                        yield Ok::<_, std::convert::Infallible>(
                            Event::default().event(CHUNK).data(payload.to_string()),
                        );
                        // The connection asks for the next item.
                        if let Some(stop) = &stop {
                            stop.next_is_awaited();
                        }
                    }
                    Err(reason) => {
                        let failure = unencodable_item();
                        ending.end(stopped_short(&route, run.as_deref(), &failure, &reason));
                        yield Ok(failed(&failure));
                        break;
                    }
                },
                Some(Err(err)) => {
                    let full = err.to_string();
                    let failure = public_failure(&RunError::Interp(err));
                    ending.end(stopped_short(&route, run.as_deref(), &failure, &full));
                    yield Ok(failed(&failure));
                    break;
                }
                None => {
                    ending.end(StreamEnded::Completed);
                    yield Ok(Event::default().event(COMPLETED).data("null"));
                    break;
                }
            }
        }
    };
    Sse::new(events).into_response()
}

/// The stream's next item, or, past the request's time limit, the stop it
/// ends with: the run it belongs to is recorded as ended by it.
async fn next_in_time(stream: &StreamValue, stop: Option<&RequestStop>) -> Option<Result<corvid_vm::Value, corvid_vm::InterpError>> {
    let Some(stop) = stop else { return stream.next().await };
    match stop.in_time(stream.next()).await {
        Some(next) => next,
        None => {
            let late = corvid_vm::out_of_time(stop, corvid_ast::Span::new(0, 0));
            stream.end_with(&late);
            Some(Err(late))
        }
    }
}

/// How a stream of `route` that stopped short with `failure` ended, logged
/// in the words its record uses: when the person who started its run
/// cancelled it, their stop; otherwise the failure, with its full text.
fn stopped_short(route: &str, run: Option<&RunProgress>, failure: &PublicFailure, full: &str) -> StreamEnded {
    let ended = StreamEnded::Failed { detail: failure.detail.clone() };
    if super::action_runs::stream_stopped_by_person(run, &ended) {
        super::action_runs::log_stopped(route);
    } else {
        log_failure(route, failure, full);
    }
    ended
}

fn failed(failure: &PublicFailure) -> Event {
    Event::default().event(FAILED).data(failure.body().to_string())
}

/// How a stream is ended, once: by its last event, or, dropped before one
/// because the caller went away, as the caller having left.
struct Ending {
    on_end: Option<OnStreamEnd>,
    /// The items handed to the connection so far.
    sent: u64,
}

impl Ending {
    fn end(&mut self, ended: StreamEnded) {
        if let Some(on_end) = self.on_end.take() {
            on_end(ended, self.sent);
        }
    }
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.end(StreamEnded::CallerLeft);
    }
}
