//! A retried action call answered once in a built server's route runner
//! (`docs/proposals/built-servers-answer-retries-once.md`).
//!
//! The decision is the store's, the one `corvid serve` makes
//! ([`crate::answered_calls::AnsweredCalls::admit`]), in the file serve
//! keeps it in under the data directory. A runner serves one request, so
//! the store is a file several runners share; its arrival is one immediate
//! transaction, and of several calls with one key exactly one runs.
//!
//! - A refusal is answered in serve's words before the action runs.
//! - A kept answer is answered as it was first given, with every header it
//!   was kept with and [`REPLAYED_HEADER`](crate::answered_calls::REPLAYED_HEADER).
//! - A first call runs, and the runner names it to the server on a line of
//!   its own ([`KEEP_LINE`]). The server composes the answer, then hands it
//!   back to a short run of the runner ([`keep_when_asked`]) that keeps it,
//!   since only the server sees the answer's final headers. When the
//!   server stops a first call because its caller left, it hands back the
//!   call stopped instead, and the same short run keeps the answer for a
//!   call that stopped part way.

use serde::Deserialize;
use serde_json::{json, Value};

use super::route_runner_exports::{answer_refused_envelope, bad_request, now_ms, stop};
use crate::answered_calls::{Admitted, AnsweredCalls, KeptAnswer, KeptCall, StoreProblem, REPLAYED_HEADER};

/// The start of the line on standard error that names the call whose
/// answer the server keeps for its retries, as JSON ([`KeptCall`]).
pub const KEEP_LINE: &str = "corvid-keep-answer: ";

/// The environment variable that asks the runner to keep an answer.
pub const KEEP_ANSWER_ENV: &str = "CORVID_KEEP_ANSWER";

/// Headers the built server writes on every answer it gives, about the
/// delivery and not the answer: a retry gets its own.
const DELIVERY_HEADERS: [&str; 4] = ["x-corvid-request-id", "connection", "content-length", "date"];

/// The store beside the activity history, at the path `corvid serve`
/// keeps it in.
///
/// A server told to keep nothing (`CORVID_SERVE_STATE=memory`) gives its
/// runners the directory it made for this run, where its sign-ins are
/// kept, and removes it when it stops: answers kept there last as long as
/// the server runs, as `corvid serve` keeps them in memory.
fn store(kept_ms: u64) -> Result<AnsweredCalls, StoreProblem> {
    let data_dir = crate::data_dir::from_environment()
        .and_then(|dir| dir.ok_or_else(|| "CORVID_SERVE_DATA_DIR is not set".to_string()))
        .map_err(StoreProblem::Failed)?;
    let switches = super::build_mark::honoured().map_err(StoreProblem::Failed)?;
    Ok(AnsweredCalls::open(Some(&data_dir.join("answered_calls.sqlite")), kept_ms)?.saying_still_running_every(switches.still_running_every()))
}

/// Admit an action call that carries an `Idempotency-Key`, after its caller
/// is checked and its input decoded, as `corvid serve` admits it. Returns
/// only for the first call with the key, once the server has been told to
/// keep its answer.
pub(super) fn admit(kept_ms: Option<u64>, action: &str, actor: Option<&str>, raw_key: &str, content_type: &str, body: &[u8]) {
    let Some(kept_ms) = kept_ms else { bad_request(corvid_public_json::action_input_refusals::RETRIES_NOT_DECLARED.0, corvid_public_json::action_input_refusals::RETRIES_NOT_DECLARED.1) };
    let calls = match store(kept_ms) {
        Ok(calls) => std::sync::Arc::new(calls),
        Err(problem) => refuse(action, problem.into()),
    };
    // The run the answer names if the call stops part way: this request's,
    // when the server records it, as its answer names it (`RUN_LINE`).
    let run = super::state::bridge_if_initialized().map(|bridge| bridge.corvid_runtime()).filter(|runtime| runtime.tracer().is_enabled()).map(|runtime| runtime.tracer().run_id().to_string());
    let now = now_ms();
    // Answers past their declared time are forgotten first. The store is a
    // file that outlives the server, so nothing else would: it would grow
    // without end and keep an action's answer longer than the source says.
    // A sweep that finds the store busy is left to the next call; the call
    // itself is not held to it.
    let _ = calls.sweep(now);
    match calls.admit(actor, action, raw_key.as_bytes(), content_type, body, run.as_deref(), now) {
        Ok(Admitted::First(call)) => {
            eprintln!("{KEEP_LINE}{}", serde_json::to_string(&call).unwrap_or_default());
            say_still_running(calls, call);
        }
        Ok(Admitted::Answered(kept)) => replay(kept),
        Err(refusal) => refuse(action, refusal),
    }
}

/// Answer a keyed call that is not run. A store that failed answers 500,
/// and one busy for the whole wait 503 with the call not run: neither is a
/// refusal, and neither is recorded as one.
fn refuse(action: &str, refusal: crate::answered_calls::RetryRefusal) -> ! {
    if let Some(cause) = refusal.cause() {
        say!("corvid server: POST /actions/{action} failed ({}): {cause}", crate::answered_calls::STORE_FAILED.0);
    }
    answer_refused_envelope(refusal.status(), refusal.body())
}

/// While this runner runs the first call with its key, say so to the
/// store as often as it asks ([`AnsweredCalls::still_running_every`]),
/// so however long the call runs, a retry is told it still runs and the
/// action is not started again beside it. The saying ends with the runner:
/// a runner stopped part way is heard from no more, and a retry is told it
/// stopped part way once the store's silent wait has passed, or at once
/// when the server that stopped it said so. A store busy at one saying is
/// told at the next.
fn say_still_running(calls: std::sync::Arc<AnsweredCalls>, call: KeptCall) {
    std::thread::spawn(move || loop {
        std::thread::sleep(calls.still_running_every());
        let _ = calls.still_running(&call, now_ms());
    });
}

/// Give back a kept answer, as it was first given, marked as a replay.
fn replay(kept: KeptAnswer) -> ! {
    let mut headers: Vec<(String, String)> = kept.headers;
    headers.push((REPLAYED_HEADER.to_string(), "true".to_string()));
    let envelope = json!({
        "status": kept.status,
        "location": Value::Null,
        "set_cookies": [],
        "headers": headers,
        "body": { "kept": corvid_crypto::Bytes::new(&kept.body).to_base64_url() },
    });
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(envelope.to_string().as_bytes());
    let _ = out.flush();
    super::process_end::end_process(super::route_runner_exports::ANSWER_EXIT)
}

/// What the server hands back to keep for a first call: the answer it gave,
/// or that it stopped the call because its caller left.
#[derive(Deserialize)]
#[serde(untagged)]
enum ToKeep {
    Answer(AnswerToKeep),
    Stopped(StoppedToKeep),
}

/// The answer the server gave a first call, handed back to keep.
#[derive(Deserialize)]
struct AnswerToKeep {
    call: KeptCall,
    status: u16,
    headers: Vec<(String, String)>,
    /// The body, base64url.
    body: String,
}

/// A first call the server stopped before it answered, because its caller
/// left, and the run it ran as when the server records it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoppedToKeep {
    call: KeptCall,
    stopped: bool,
    run: Option<String>,
}

/// Keep the answer the server gave a first call, when the server asks
/// ([`KEEP_ANSWER_ENV`]): every header but those carrying a secret and
/// those about the delivery. Ends the run.
pub(super) fn keep_when_asked(kept_ms: Option<u64>) {
    if std::env::var(KEEP_ANSWER_ENV).ok().as_deref() != Some("1") {
        return;
    }
    super::state::not_a_run();
    let mut line = String::new();
    {
        use std::io::Read;
        std::io::stdin().read_to_string(&mut line).unwrap_or_else(|error| stop(format!("the answer to keep could not be read: {error}")));
    }
    let given: ToKeep = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the answer to keep does not read: {error}")));
    let keeping = match given {
        ToKeep::Answer(given) => {
            let body = corvid_crypto::Bytes::from_base64_url(&given.body).unwrap_or_else(|error| stop(format!("the answer to keep does not read: {error}")));
            Keeping::Answer(
                given.call,
                KeptAnswer {
                    status: given.status,
                    headers: given
                        .headers
                        .into_iter()
                        .filter(|(name, _)| crate::answered_calls::keeps_header(name) && !DELIVERY_HEADERS.iter().any(|own| name.eq_ignore_ascii_case(own)))
                        .collect(),
                    body: body.as_slice().to_vec(),
                },
            )
        }
        ToKeep::Stopped(StoppedToKeep { call, stopped: true, run }) => Keeping::Stopped(call, run),
        ToKeep::Stopped(_) => stop("the answer to keep does not read: a stopped call says `stopped: true`".into()),
    };
    let kept_ms = kept_ms.unwrap_or_else(|| stop("internal compiler error: an answer was kept by a program that keeps none".into()));
    // The call has run, so opening the store is offered the patience that
    // saving the answer has ([`KEEP_TRIES`] waits): giving up would leave
    // its key held as running and let the action run again once it counts
    // as unfinished.
    let mut tries = 0;
    let opened = loop {
        tries += 1;
        match store(kept_ms) {
            Err(StoreProblem::Busy) if tries < crate::answered_calls::KEEP_TRIES => continue,
            opened => break opened,
        }
    };
    let kept = opened.and_then(|calls| match &keeping {
        Keeping::Answer(call, answer) => calls.answer(&call.actor, &call.action, &call.key, answer, now_ms()),
        Keeping::Stopped(call, run) => calls.stopped(call, run.as_deref(), now_ms()),
    });
    match kept {
        Ok(()) => super::process_end::end_process(0),
        Err(problem) => {
            say!("corvid: an answer could not be kept for retries: {problem}");
            super::process_end::end_process(1)
        }
    }
}

/// What a short run keeps for a first call.
enum Keeping {
    Answer(KeptCall, KeptAnswer),
    Stopped(KeptCall, Option<String>),
}
