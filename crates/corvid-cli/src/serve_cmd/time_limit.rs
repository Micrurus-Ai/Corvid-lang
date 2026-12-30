//! A request's declared time limit, kept by `corvid serve`
//! (`docs/proposals/a-request-time-limit-is-declared.md`).
//!
//! The rule for which limit applies, its clock and its words are
//! `corvid_runtime::request_limit`'s, shared with a built server. How a
//! run is stopped is `corvid_runtime::request_stop`'s and the
//! interpreter's (`corvid_vm`): the run ends itself, rolls back, and its
//! trace and its call's record are written where every run's are.
//!
//! This file keeps the caller's side: the request runs on a task of its
//! own, so its caller is answered at the limit even while the program is
//! in one long step that cannot be cut short. A task whose caller was
//! answered goes on only until that step ends, and then records its end.

use std::future::Future;
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use corvid_driver::Runtime;
use corvid_ir::IrFile;
use corvid_runtime::request_limit::{late_answer_body, RequestLimit, LATE_STATUS};
use corvid_runtime::request_stop::RequestStop;

use super::ServeState;

/// How long past its limit a request's run is given to end itself before
/// its caller is answered without it: the second a built server gives its
/// runner. A run stops within a step, so its caller is almost always
/// answered at the limit, with the run's record already written.
const TO_END_ITSELF: Duration = Duration::from_secs(1);

/// The limit the route or action whose handler is `handler` runs under.
pub(super) fn of_handler(ir: &IrFile, handler: &str) -> RequestLimit {
    let route = ir
        .servers
        .iter()
        .find_map(|server| server.routes.iter().find(|route| route.handler_agent == handler).map(|route| (server, route)));
    if let Some((server, route)) = route {
        return of_entry([server], route.timeout.as_ref());
    }
    let action = ir.actions.iter().find(|action| ir.agents.iter().any(|agent| agent.id == action.agent && agent.name == handler));
    of_entry(&ir.servers, action.and_then(|action| action.timeout.as_ref()))
}

/// The limit of an entry point `servers` answer, whose own line is `own`,
/// by the one rule (`RequestLimit::for_action`): a route is answered by one
/// server, an action by every one.
fn of_entry<'a>(servers: impl IntoIterator<Item = &'a corvid_ir::IrServer>, own: Option<&corvid_ast::RequestTimeout>) -> RequestLimit {
    // The checker refuses an action whose servers disagree, so a program
    // that runs always has one answer.
    RequestLimit::for_action(servers.into_iter().map(|server| server.timeout.as_ref()), own).unwrap_or(RequestLimit::Undeclared)
}

/// `runtime`, whose run is stopped at `limit`'s end; `runtime` itself when
/// it sets none. The clock starts now.
pub(super) fn limited(runtime: &Runtime, limit: RequestLimit) -> Runtime {
    match RequestStop::started(limit) {
        Some(stop) => runtime.with_request_stop(stop),
        None => runtime.clone(),
    }
}

/// The work of one request on its own task, which ends with its caller: a
/// caller who leaves drops this, and the work stops where it next waits.
struct EndsWithItsCaller<T>(Option<tokio::task::JoinHandle<T>>);

impl<T> Drop for EndsWithItsCaller<T> {
    fn drop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

/// What `work`, a run on `runtime`, gives, or `None` at the limit of
/// `runtime`'s request when the run is still in a step that cannot be cut
/// short: it is left to end after that step. With no limit, `work` runs
/// here, as part of its caller's request. `route` is what the server's log
/// calls the request.
pub(super) async fn in_time<T: Send + 'static>(route: &str, runtime: &Runtime, work: impl Future<Output = T> + Send + 'static) -> Option<T> {
    let Some(stop) = runtime.request_stop().cloned() else { return Some(work.await) };
    let mut running = EndsWithItsCaller(Some(tokio::spawn(work)));
    let task = running.0.as_mut().expect("the task was just started");
    let ended = tokio::select! {
        biased;
        ended = task => Some(ended),
        () = stop.late_by(TO_END_ITSELF) => None,
    };
    // Ended, or left to end: either way its caller no longer ends it.
    running.0 = None;
    match ended {
        Some(Ok(given)) => Some(given),
        // A run that panicked ends its request as it did on the
        // connection's own task.
        Some(Err(stopped)) => match stopped.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            Err(_) => unreachable!("only a request dropped with its caller stops its task"),
        },
        None => {
            eprintln!(
                "corvid serve: {route}: still in one step a second past its {}-second limit; its caller is answered without it, and the program ends when that step does",
                stop.seconds()
            );
            None
        }
    }
}

/// The answer to one request, which `answering`, a run on `runtime`, gives
/// in time, or else the late request's answer, naming the same run. The
/// run's trace is sent on by the task that ends it
/// (`run_route::with_run_header`).
pub(super) async fn answer_in_time(state: &ServeState, route: &str, runtime: &Runtime, answering: impl Future<Output = Response> + Send + 'static) -> Response {
    match in_time(route, runtime, answering).await {
        Some(answer) => answer,
        None => super::run_route::naming_its_run(state, runtime, late_answer(seconds(runtime))),
    }
}

/// The answer to a request past its limit of `seconds`.
fn late_answer(seconds: u64) -> Response {
    let status = StatusCode::from_u16(LATE_STATUS).unwrap_or(StatusCode::GATEWAY_TIMEOUT);
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], late_answer_body(seconds)).into_response()
}

/// The error a run on `runtime` past its limit ends with.
pub(super) fn late(runtime: &Runtime) -> corvid_driver::RunError {
    let kind = corvid_vm::InterpErrorKind::RequestTimeLimit { seconds: seconds(runtime) };
    corvid_driver::RunError::Interp(corvid_vm::InterpError::new(kind, corvid_ast::Span::new(0, 0)))
}

/// [`late`], when the request whose run is `opened` is past its limit
/// before its program ran at all: the run then holds nothing that failed,
/// so what ended the request is recorded here.
pub(super) fn late_before_it_ran(opened: &Runtime) -> Option<corvid_driver::RunError> {
    if !opened.request_stop()?.is_late() {
        return None;
    }
    corvid_runtime::record_refused_request(opened, LATE_STATUS, late_answer_body(seconds(opened)).as_bytes());
    Some(late(opened))
}

fn seconds(runtime: &Runtime) -> u64 {
    runtime.request_stop().map_or(0, |stop| stop.seconds())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    fn a_runtime(seconds: u64) -> Runtime {
        limited(&Runtime::builder().build(), RequestLimit::Seconds(seconds))
    }

    /// One long step holds its thread past the limit: the caller is
    /// answered without it, and the step's task ends by itself after it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_caller_is_answered_while_one_long_step_goes_on() {
        let ended = Arc::new(AtomicBool::new(false));
        let ends = ended.clone();
        let asked = Instant::now();
        let given = in_time("GET /slow", &a_runtime(1), async move {
            std::thread::sleep(Duration::from_secs(4));
            ends.store(true, Ordering::SeqCst);
        })
        .await;
        assert_eq!(given, None);
        assert!(asked.elapsed() < Duration::from_millis(2_800), "answered after {:?}", asked.elapsed());
        assert!(!ended.load(Ordering::SeqCst));
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        assert!(ended.load(Ordering::SeqCst), "the task was left to end and record its end");
    }

    /// The work of a caller who leaves stops, as it does with no limit.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_work_of_a_caller_that_left_is_dropped() {
        struct Dropped(Arc<AtomicBool>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let dropped = Arc::new(AtomicBool::new(false));
        let held = Dropped(dropped.clone());
        let runtime = a_runtime(60);
        let call = in_time("GET /slow", &runtime, async move {
            let _held = held;
            std::future::pending::<()>().await
        });
        assert!(tokio::time::timeout(Duration::from_millis(100), call).await.is_err());
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn work_with_no_limit_runs_as_part_of_its_request() {
        let runtime = limited(&Runtime::builder().build(), RequestLimit::NoLimit);
        assert!(runtime.request_stop().is_none());
        assert_eq!(in_time("GET /slow", &runtime, async { 7 }).await, Some(7));
    }
}
