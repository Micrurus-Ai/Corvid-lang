//! Recording and replaying table operations (B09 P1b).
//!
//! A table operation is recorded like a tool call: a `ToolCall` event
//! named `table:<Table>.<op>` with its arguments, then a `ToolResult`
//! with the outcome, preceded by a `DbTiming` event saying how long the
//! operation waited for a connection and ran. Replay serves the recorded outcome through the
//! same cursor tool calls use, so a replayed run reproduces the rows it
//! read and the outcomes of its writes without touching the database,
//! and a run whose operations differ from the trace diverges loudly.

use super::Runtime;
use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use corvid_trace_schema::TraceEvent;
use serde_json::Value as J;
use std::future::Future;

impl Runtime {
    /// A table operation a held request's record covers: a read or a write
    /// of the program's own tables. In a run of a request held for
    /// approval (`crate::held_record`), before its last approved step it
    /// is served from the record; a read of a table the request never
    /// wrote runs live instead, as its check, so a change since the
    /// reviewer looked is seen. After the last step, and on the first run,
    /// its answer is recorded, inside an `atomic:` block only once the
    /// block commits. Otherwise it is [`Self::recorded_table_call`].
    pub(crate) async fn recorded_table_op<F, Fut>(
        &self,
        name: &str,
        args: Vec<J>,
        transaction: Option<&crate::tables::TableTransaction>,
        live: F,
    ) -> Result<J, RuntimeError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<J, RuntimeError>>,
    {
        let held = match self.held_record() {
            Some(record) if self.durable_job().is_none() && self.replay_source()?.is_none() => record,
            _ => return self.recorded_table_call(name, args, live).await,
        };
        let operation = name.strip_prefix("table:").unwrap_or(name);
        let (table, op) = operation.rsplit_once('.').unwrap_or((operation, ""));
        if held.before_last_step() && !crate::held_record::TABLE_WRITES.contains(&op) && !held.wrote_table(table)? {
            return self.recorded_table_call(name, args, live).await;
        }
        let identity = serde_json::json!({ "tool": name, "args": args });
        let call = format!("`{operation}`");
        match self.held_lookup(held, name, &identity, &call)? {
            super::job_journal::Journaled::Served(outcome) => {
                if self.tracer.is_enabled() {
                    self.tracer.emit(TraceEvent::ToolCall { ts_ms: now_ms(), run_id: self.tracer.run_id().to_string(), tool: name.to_string(), args });
                    self.tracer.emit(TraceEvent::ToolResult { ts_ms: now_ms(), run_id: self.tracer.run_id().to_string(), tool: name.to_string(), result: outcome.clone() });
                }
                Ok(outcome)
            }
            super::job_journal::Journaled::Record(label) => {
                let outcome = self.recorded_table_call(name, args, live).await?;
                match transaction {
                    Some(transaction) => transaction.hold_for_record(label, outcome.clone()),
                    None => held.record(&label, &outcome)?,
                }
                Ok(outcome)
            }
            super::job_journal::Journaled::Off => self.recorded_table_call(name, args, live).await,
        }
    }

    /// Run `live` and record it, or serve it from the replay trace.
    pub(crate) async fn recorded_table_call<F, Fut>(
        &self,
        name: &str,
        args: Vec<J>,
        live: F,
    ) -> Result<J, RuntimeError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<J, RuntimeError>>,
    {
        if let Some(replay) = self.replay_source()? {
            return replay.replay_tool_call(name, &args);
        }
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                args,
            });
        }
        let (outcome, timing) = crate::tables::timing::measured(live()).await;
        if self.tracer.is_enabled() {
            if timing.statements > 0 {
                self.tracer.emit(TraceEvent::DbTiming {
                    ts_ms: now_ms(),
                    run_id: self.tracer.run_id().to_string(),
                    tool: name.to_string(),
                    wait_us: micros(timing.wait),
                    statement_us: micros(timing.statement),
                    statements: timing.statements,
                });
            }
            let result = match &outcome {
                Ok(value) => value.clone(),
                Err(error) => crate::replay::recorded_failure(error),
            };
            self.tracer.emit(TraceEvent::ToolResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                result,
            });
        }
        outcome
    }
}

/// Whole microseconds, saturating: no operation runs for 584,000 years.
fn micros(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}
