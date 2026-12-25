//! What a run receipt and its reads say, in one place for both servers.
//!
//! A caller that sends `Prefer: respond-async` on an action's POST gets a
//! `202` receipt, then reads the run at `/runs/<run>`, follows it at
//! `/runs/<run>/progress`, and may stop it at `/runs/<run>/cancel`. `corvid
//! serve` answers these today; a built server answers them with the same
//! bodies, so a page or an assistant cannot tell the two apart. Each body
//! and refusal word is defined here once and both servers take it from
//! here.

use serde_json::{json, Value};

use crate::run_progress::ProgressSnapshot;

/// The HTTP status a cancelled run's result carries.
pub const CANCELLED_STATUS: u16 = 499;

/// How long a finished run stays readable, so a page that reconnects late
/// still reads its outcome.
pub const FINISHED_RUN_RETENTION_MS: u64 = 15 * 60 * 1000;

/// The refusal of a read or cancel of a run the caller may not see, or that
/// does not exist: the two are answered alike, so a run's existence is
/// never revealed.
pub const UNKNOWN_RUN: &str = "unknown_run";
pub const UNKNOWN_RUN_DETAIL: &str = "no run with this ID is readable by this caller";

/// The refusal of a run receipt for an action that runs without a sign-in.
pub const NEEDS_SIGN_IN: &str = "respond_async_needs_sign_in";

/// Why [`NEEDS_SIGN_IN`] is refused, for the action named `action`.
pub fn needs_sign_in_detail(action: &str) -> String {
    format!("`{action}` runs without a sign-in, so a run receipt would have no one to bind it to; call it without `Prefer: respond-async`")
}

/// A new run's ID: `r` and a random token, so one run's ID says nothing
/// of another's.
pub fn new_run_id() -> String {
    format!("r{}", crate::sign_in::pkce::random_token())
}

/// What a cancelled run answers in its status read.
pub fn cancelled_result() -> Value {
    json!({ "error": "cancelled", "detail": "the person who started this run cancelled it" })
}

/// The status URL of run `run`, which the receipt gives in `Location`.
pub fn status_url(run: &str) -> String {
    format!("/runs/{run}")
}

/// The body of the `202` receipt for run `run`.
pub fn receipt(run: &str) -> Value {
    json!({ "kind": "action_run", "run": run, "progress": format!("{}/progress", status_url(run)) })
}

/// The body of a status read: the run's snapshot, its result once it ended
/// (the status and body its ordinary reply would have carried), and the
/// action it runs.
pub fn status_body(snapshot: &ProgressSnapshot, result: Option<(u16, &Value)>, action: &str) -> Value {
    let mut body = serde_json::to_value(snapshot).unwrap_or_default();
    if let (Some(object), Some((status, result))) = (body.as_object_mut(), result) {
        object.insert("result".into(), json!({ "status": status, "body": result }));
    }
    if let Some(object) = body.as_object_mut() {
        object.insert("action".into(), Value::String(action.to_string()));
    }
    body
}

/// The event type of each snapshot on a run's progress stream.
pub const PROGRESS_EVENT: &str = "progress";

/// How often a progress stream with nothing new checks again that its
/// reader may still read the run, so a revoked session or role ends
/// delivery while the run is idle.
pub const ACCESS_RECHECK_MS: u64 = 1000;

/// What a built program's route runner writes on standard error before
/// each snapshot of its run's progress (see [`progress_line`]), for its
/// server to keep and serve.
pub const PROGRESS_LINE: &str = "corvid-progress: ";

/// The line a built server writes on its route runner's standard input,
/// after the call's body, when the person who started the run cancels it.
pub const CANCEL_LINE: &str = "cancel";

/// A snapshot as a runner sends it to its server: the snapshot a status
/// read gives, with its `id`, which orders it and which an event carries
/// as its own ID and a status read leaves out.
pub fn progress_line(snapshot: &ProgressSnapshot) -> String {
    let mut line = serde_json::to_value(snapshot).unwrap_or_default();
    if let Some(object) = line.as_object_mut() {
        object.insert("id".into(), json!(snapshot.id));
    }
    line.to_string()
}

/// Whether the `Prefer` header values ask for a run receipt: one of their
/// preferences is `respond-async`, whatever its parameters.
pub fn prefers_async<'a>(values: impl IntoIterator<Item = &'a str>) -> bool {
    values.into_iter().any(|value| {
        value.split(',').any(|preference| preference.split(';').next().is_some_and(|token| token.trim().eq_ignore_ascii_case("respond-async")))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_progress_line_is_the_snapshot_with_its_id() {
        let progress = crate::run_progress::RunProgress::new("r1");
        progress.open_group(None, "parallel".into(), 2);
        let snapshot = progress.snapshot();
        let line: Value = serde_json::from_str(&progress_line(&snapshot)).unwrap();
        let mut expected = serde_json::to_value(&snapshot).unwrap();
        expected["id"] = json!(1);
        assert_eq!(line, expected);
        assert_eq!(line["groups"][0]["total"], 2);
    }

    use super::*;
    use crate::run_progress::RunProgress;

    // These hold the words pages, assistants and the error reference read,
    // byte for byte. Changing one changes what a program is told.

    #[test]
    fn a_receipt_names_its_run_and_its_progress() {
        assert_eq!(receipt("r1").to_string(), r#"{"kind":"action_run","progress":"/runs/r1/progress","run":"r1"}"#);
        assert_eq!(status_url("r1"), "/runs/r1");
    }

    #[test]
    fn a_cancelled_run_says_its_person_cancelled_it() {
        assert_eq!(CANCELLED_STATUS, 499);
        assert_eq!(cancelled_result().to_string(), r#"{"detail":"the person who started this run cancelled it","error":"cancelled"}"#);
    }

    #[test]
    fn the_refusals_keep_their_words() {
        assert_eq!(UNKNOWN_RUN, "unknown_run");
        assert_eq!(UNKNOWN_RUN_DETAIL, "no run with this ID is readable by this caller");
        assert_eq!(NEEDS_SIGN_IN, "respond_async_needs_sign_in");
        assert_eq!(
            needs_sign_in_detail("tell"),
            "`tell` runs without a sign-in, so a run receipt would have no one to bind it to; call it without `Prefer: respond-async`"
        );
        assert_eq!(FINISHED_RUN_RETENTION_MS, 900_000);
    }

    #[test]
    fn a_status_read_carries_its_result_and_action() {
        let progress = RunProgress::new("r1");
        let running = status_body(&progress.snapshot(), None, "tell");
        assert_eq!(running["action"], "tell");
        assert!(running.get("result").is_none());
        let ended = status_body(&progress.snapshot(), Some((200, &json!({"n": 1}))), "tell");
        assert_eq!(ended["result"], json!({"status": 200, "body": {"n": 1}}));
    }

    #[test]
    fn respond_async_is_read_among_other_preferences() {
        assert!(prefers_async(["return=minimal, respond-async; wait=10"]));
        assert!(prefers_async(["return=minimal", "Respond-Async"]));
        assert!(!prefers_async(["return=minimal"]));
        assert!(!prefers_async([]));
    }
}
