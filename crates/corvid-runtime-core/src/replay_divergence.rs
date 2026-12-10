//! Replay-divergence error type.
//!
//! Surfaces the precise mismatch when a replay run sees an event
//! shape different from the recorded trace. The compile-time half
//! of the `replay.deterministic_pure_path` guarantee is enforced
//! by `TypeErrorKind::NonReplayableCall` /
//! `TypeErrorKind::NonDeterministicCall` in `corvid-types`; this
//! runtime divergence catches the cases the compile-time check
//! could not statically prove.
//!
//! Lives in `corvid-runtime-core` so the browser playground's
//! future replay path (33J7b-3g) can surface divergence diagnostics
//! without depending on the native runtime's tokio / DB surface.
//! `corvid-runtime` re-exports through its `replay` module so
//! existing native consumers see no API change.

use corvid_trace_schema::TraceEvent;

#[derive(Debug, Clone)]
pub struct ReplayDivergence {
    pub step: usize,
    pub expected: TraceEvent,
    pub got_kind: &'static str,
    pub got_description: String,
}

impl ReplayDivergence {
    /// Stable id of the public Corvid guarantee this runtime error
    /// enforces — `replay.deterministic_pure_path`. The compile-time
    /// portion of the same guarantee is enforced by
    /// `TypeErrorKind::NonReplayableCall` /
    /// `TypeErrorKind::NonDeterministicCall` in `corvid-types`;
    /// this runtime divergence catches the cases the compile-time
    /// check could not statically prove.
    pub const fn guarantee_id(&self) -> &'static str {
        "replay.deterministic_pure_path"
    }
}

impl std::fmt::Display for ReplayDivergence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (kind, recorded) = recorded_event(&self.expected);
        write!(
            f,
            "replay divergence at step {} (line {} of the trace): the trace recorded `{kind}` next, and this run did `{}` ({}).\n  recorded: {recorded}",
            self.step,
            self.step + 1,
            self.got_kind,
            self.got_description
        )
    }
}

/// A recorded event for a person to read: its kind, and its own fields
/// as the trace file writes them, without the time and run id every
/// event carries. Long values are cut, since the trace has them in full.
/// It used to be the event's Rust debug form.
fn recorded_event(event: &TraceEvent) -> (String, String) {
    const SHOWN: usize = 400;
    let mut fields = match serde_json::to_value(event) {
        Ok(serde_json::Value::Object(fields)) => fields,
        _ => return ("event".into(), format!("{event:?}")),
    };
    let kind = match fields.remove("kind") {
        Some(serde_json::Value::String(kind)) => kind,
        _ => "event".into(),
    };
    fields.remove("ts_ms");
    fields.remove("run_id");
    let text = serde_json::Value::Object(fields).to_string();
    if text.chars().count() <= SHOWN {
        return (kind, text);
    }
    let cut: String = text.chars().take(SHOWN).collect();
    (kind, format!("{cut}... (cut; the trace has the rest)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_divergence_reads_as_what_was_recorded_and_what_the_run_did() {
        let divergence = ReplayDivergence {
            step: 4,
            expected: TraceEvent::ToolCall { ts_ms: 1, run_id: "run-1".into(), tool: "lookup".into(), args: vec![serde_json::json!("ord_42")] },
            got_kind: "llm_call",
            got_description: "prompt `summarize`".into(),
        };
        let shown = divergence.to_string();
        assert!(shown.starts_with("replay divergence at step 4 (line 5 of the trace): the trace recorded `tool_call` next, and this run did `llm_call` (prompt `summarize`)."), "{shown}");
        assert!(shown.contains("recorded: {") && shown.contains("\"tool\":\"lookup\"") && shown.contains("ord_42"), "{shown}");
        // Not the Rust debug form, and not the fields every event has.
        assert!(!shown.contains("ToolCall {") && !shown.contains("ts_ms") && !shown.contains("run-1"), "{shown}");

        let long = ReplayDivergence {
            expected: TraceEvent::ToolCall { ts_ms: 1, run_id: "run-1".into(), tool: "lookup".into(), args: vec![serde_json::json!("x".repeat(2000))] },
            ..divergence
        };
        let shown = long.to_string();
        assert!(shown.len() < 800 && shown.ends_with("(cut; the trace has the rest)"), "{shown}");
    }
}

impl std::error::Error for ReplayDivergence {}
