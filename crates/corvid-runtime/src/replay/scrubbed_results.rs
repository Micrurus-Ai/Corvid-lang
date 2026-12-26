//! Replaying a recorded result that a secret was taken out of.
//!
//! Two ways put `<redacted>` in a recorded result where the live program
//! received a secret's text:
//!
//! - A tool that echoes a `Secret` argument it was given has the text
//!   replaced in its recorded `ToolResult`, marked with
//!   [`CORVID_SECRET_SCRUBBED_KEY`].
//! - Every trace replaces an environment secret (see `crate::redact`)
//!   wherever it appears, so a tool or prompt result that held one is
//!   recorded with `<redacted>` in its place, unmarked.
//!
//! Replay cannot reproduce the text, which the trace never held, so it
//! serves the recorded form and says so: each such call prints one
//! warning naming the tool or prompt and keeps it for
//! `Runtime::replay_secret_scrub_warnings`. The warning never holds the
//! secret, and the replay never differs from the recording silently.
//!
//! An unmarked result is told by the `<redacted>` text itself: the trace
//! keeps no other sign of where a secret was. A result whose own text was
//! `<redacted>` also warns; that costs a warning, never a silent replay.

use crate::secret_arguments::{CORVID_SECRET_SCRUBBED_KEY, REDACTED_SECRET};
use corvid_trace_schema::TraceEvent;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub(crate) struct ReplayScrubbedResults {
    warnings: Arc<Mutex<Vec<String>>>,
}

impl ReplayScrubbedResults {
    /// `event` with a scrubbed tool result unwrapped to its recorded,
    /// scrubbed form, warning when it was scrubbed or holds a replaced
    /// environment secret. Any other event is returned unchanged.
    pub(crate) fn unwrap(&self, tool: &str, event: TraceEvent) -> TraceEvent {
        let TraceEvent::ToolResult { ts_ms, run_id, tool: recorded_tool, mut result } = event else {
            return event;
        };
        let Some(marker) = result.as_object_mut().and_then(|fields| fields.remove(CORVID_SECRET_SCRUBBED_KEY)) else {
            self.warn_if_redacted("tool", tool, &result);
            return TraceEvent::ToolResult { ts_ms, run_id, tool: recorded_tool, result };
        };
        let what = if marker == serde_json::Value::Bool(true) {
            // An error record: the remaining fields are the error.
            "error message"
        } else {
            result = marker;
            "result"
        };
        self.warn(format!(
            "warning: replaying tool `{tool}` with its recorded {what}, in which a secret the tool echoed was replaced by `<redacted>`; the live run received the real {what}, so this replay can differ from it from here on"
        ));
        TraceEvent::ToolResult { ts_ms, run_id, tool: recorded_tool, result }
    }

    /// Warns once when the recorded result `value` of the `kind` call
    /// `name` (a tool or a prompt) holds `<redacted>` where the trace
    /// replaced an environment secret.
    pub(crate) fn warn_if_redacted(&self, kind: &str, name: &str, value: &serde_json::Value) {
        // `<` and `>` are written as they are inside serialized JSON, so
        // the marker is found in any string or map key the value holds.
        if !value.to_string().contains(REDACTED_SECRET) {
            return;
        }
        let what = if value.get(super::CORVID_TOOL_ERROR_KEY).is_some() { "error message" } else { "result" };
        self.warn(format!(
            "warning: replaying {kind} `{name}` with its recorded {what}, which held a secret the trace does not keep and shows as `<redacted>`; the live run received the real {what}, so this replay can differ from it from here on"
        ));
    }

    fn warn(&self, warning: String) {
        eprintln!("{warning}");
        self.warnings.lock().expect("scrub warning lock").push(warning);
    }

    pub(crate) fn warnings(&self) -> Vec<String> {
        self.warnings.lock().expect("scrub warning lock").clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn result(value: serde_json::Value) -> TraceEvent {
        TraceEvent::ToolResult { ts_ms: 0, run_id: "r".into(), tool: "echo".into(), result: value }
    }

    #[test]
    fn unwraps_a_scrubbed_result_and_warns() {
        let results = ReplayScrubbedResults::default();
        let event = results.unwrap("echo", result(json!({"__corvid_secret_scrubbed__": "you sent <redacted>"})));
        let TraceEvent::ToolResult { result: value, .. } = event else { panic!() };
        assert_eq!(value, json!("you sent <redacted>"));
        let warnings = results.warnings();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("`echo`") && warnings[0].contains("recorded result"), "{}", warnings[0]);
    }

    #[test]
    fn unwraps_a_scrubbed_error_and_leaves_others_alone() {
        let results = ReplayScrubbedResults::default();
        let event = results.unwrap(
            "fail",
            result(json!({"__corvid_tool_error__": "bad <redacted>", "__corvid_secret_scrubbed__": true})),
        );
        let TraceEvent::ToolResult { result: value, .. } = event else { panic!() };
        assert_eq!(value, json!({"__corvid_tool_error__": "bad <redacted>"}));
        assert!(results.warnings()[0].contains("recorded error message"));
        let plain = results.unwrap("echo", result(json!({"ok": 1})));
        let TraceEvent::ToolResult { result: value, .. } = plain else { panic!() };
        assert_eq!(value, json!({"ok": 1}));
        assert_eq!(results.warnings().len(), 1);
    }

    /// A result whose environment secret the trace replaced is served as
    /// recorded, with one warning naming the call; a scrubbed result,
    /// which already warns, is not warned for twice.
    #[test]
    fn a_result_with_a_replaced_environment_secret_warns_once() {
        let results = ReplayScrubbedResults::default();
        let event = results.unwrap("fetch", result(json!({"auth": "Bearer <redacted>"})));
        let TraceEvent::ToolResult { result: value, .. } = event else { panic!() };
        assert_eq!(value, json!({"auth": "Bearer <redacted>"}));
        results.unwrap("fail", result(json!({"__corvid_tool_error__": "denied for <redacted>"})));
        results.warn_if_redacted("prompt", "summarize", &json!(["<redacted>", "<redacted>"]));
        results.unwrap("echo", result(json!({"__corvid_secret_scrubbed__": "key=<redacted>"})));
        let warnings = results.warnings();
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(warnings[0].contains("tool `fetch`") && warnings[0].contains("recorded result"), "{}", warnings[0]);
        assert!(warnings[1].contains("tool `fail`") && warnings[1].contains("recorded error message"), "{}", warnings[1]);
        assert!(warnings[2].contains("prompt `summarize`"), "{}", warnings[2]);
        assert!(warnings[3].contains("the tool echoed"), "{}", warnings[3]);
    }
}
