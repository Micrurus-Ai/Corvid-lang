//! Recording and replaying table operations (B09 P1b).
//!
//! A table operation is recorded like a tool call: a `ToolCall` event
//! named `table:<Table>.<op>` with its arguments, then a `ToolResult`
//! with the outcome, preceded by a `DbTiming` event saying how long the
//! operation waited for a connection and ran. Replay serves the recorded outcome through the
//! same cursor tool calls use, so a replayed run reproduces the rows it
//! read and the outcomes of its writes without touching the database,
//! and a run whose operations differ from the trace diverges loudly.
//!
//! The same operation, named the same way, is what a durable job that
//! runs again and a request held for approval are answered from their
//! records: one rule for a replay, a retry and an approval's run. Here is
//! where each operation meets whichever record its run has.

use super::job_journal::Journaled;
use super::{DurableJobContext, Runtime};
use crate::errors::RuntimeError;
use crate::tables::{TableRef, WriteTarget};
use crate::tracing::now_ms;
use corvid_trace_schema::TraceEvent;
use serde_json::Value as J;
use std::future::Future;

impl Runtime {
    /// A table operation a record covers: a read or a write of the
    /// program's own tables.
    ///
    /// In a durable job it is answered from the job's record when an
    /// earlier attempt finished it, and recorded when it is made
    /// ([`Self::job_table_read`]; a write comes through
    /// [`Self::recorded_table_write`]).
    ///
    /// In a run of a request held for approval (`crate::held_record`),
    /// before its last approved step it is served from the record; a read
    /// of a table the request never wrote runs live instead, as its check,
    /// so a change since the reviewer looked is seen, and its answer takes
    /// the earlier one's place in the record. After the last step,
    /// and on the first run, its answer is recorded, inside an `atomic:`
    /// block only once the block commits. Otherwise it is
    /// [`Self::recorded_table_call`].
    pub(crate) async fn recorded_table_op<F, Fut>(&self, name: &str, args: Vec<J>, table: &TableRef<'_>, live: F) -> Result<J, RuntimeError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<J, RuntimeError>>,
    {
        if self.replay_source()?.is_some() {
            return self.recorded_table_call(name, args, live).await;
        }
        if let Some(job) = self.durable_job() {
            return self.job_table_read(job, name, args, table, live).await;
        }
        let Some(held) = self.held_record() else {
            return self.recorded_table_call(name, args, live).await;
        };
        let operation = name.strip_prefix("table:").unwrap_or(name);
        let (table_name, op) = operation.rsplit_once('.').unwrap_or((operation, ""));
        let identity = serde_json::json!({ "tool": name, "args": args });
        let is_check = held.before_last_step() && !crate::held_record::TABLE_WRITES.contains(&op) && !held.wrote_table(table_name)?;
        let place = if is_check {
            Journaled::Record(held.place_of(name, &identity))
        } else {
            self.held_lookup(held, name, &identity, &format!("`{operation}`"))?
        };
        match place {
            Journaled::Served(outcome) => Ok(self.served_table_call(name, args, outcome)),
            Journaled::Record(label) => {
                let outcome = self.recorded_table_call(name, args, live).await?;
                match table.transaction {
                    Some(transaction) => transaction.hold_for_record(label, outcome.clone()),
                    None => held.record(&label, &outcome)?,
                }
                Ok(outcome)
            }
            Journaled::Off => self.recorded_table_call(name, args, live).await,
        }
    }

    /// A read in a durable job. One an earlier attempt finished is
    /// answered as it was then, so the job that runs again takes the path
    /// it took; one it had not reached is made and recorded. Outside an
    /// `atomic:` block the record is the job's journal. Inside one it
    /// commits with the block: with the block's writes, in their database
    /// (`crate::tables::job_record`), or, for a block that writes nothing,
    /// in the journal once the block commits.
    async fn job_table_read<F, Fut>(&self, job: &DurableJobContext, name: &str, args: Vec<J>, table: &TableRef<'_>, live: F) -> Result<J, RuntimeError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<J, RuntimeError>>,
    {
        let label = match job.lookup(name, &serde_json::json!({ "tool": name, "args": args }))? {
            Journaled::Off => return self.recorded_table_call(name, args, live).await,
            Journaled::Served(outcome) => return Ok(self.served_table_call(name, args, outcome)),
            Journaled::Record(label) => label,
        };
        if table.transaction.is_some() {
            if let Some(outcome) = self.job_record_of(job, table, &label).await? {
                return Ok(self.served_table_call(name, args, outcome));
            }
        }
        let outcome = self.recorded_table_call(name, args, live).await?;
        match table.transaction {
            Some(transaction) if transaction.records_a_job() => self.job_record_write(job, table, &label, &outcome).await?,
            Some(transaction) => transaction.hold_for_record(label, outcome.clone()),
            None => job.record(&label, &outcome)?,
        }
        Ok(outcome)
    }

    /// A write to one of the program's tables: `write` makes it against
    /// the target it is given and answers its outcome.
    ///
    /// In a durable job, a write an earlier attempt finished is not made
    /// again: it is answered the outcome recorded then, the row with its
    /// number and revision. One that is made is recorded in its own
    /// transaction, in the table's database (`crate::tables::job_record`),
    /// so a job stopped at any moment has the row and its record, or
    /// neither. Everywhere else it is [`Self::recorded_table_op`].
    pub(crate) async fn recorded_table_write<'t, F, Fut>(&self, name: &str, args: Vec<J>, table: &TableRef<'t>, write: F) -> Result<J, RuntimeError>
    where
        F: FnOnce(WriteTarget<'t>) -> Fut,
        Fut: Future<Output = Result<J, RuntimeError>>,
    {
        let job = match self.durable_job() {
            Some(job) if self.replay_source()?.is_none() => job,
            _ => return self.recorded_table_op(name, args, table, || write(WriteTarget::of(table))).await,
        };
        let label = match job.lookup(name, &serde_json::json!({ "tool": name, "args": args }))? {
            Journaled::Off => return self.recorded_table_call(name, args, || write(WriteTarget::of(table))).await,
            Journaled::Served(outcome) => return Ok(self.served_table_call(name, args, outcome)),
            Journaled::Record(label) => label,
        };
        if let Some(outcome) = self.job_record_of(job, table, &label).await? {
            return Ok(self.served_table_call(name, args, outcome));
        }
        if table.transaction.is_some() {
            let outcome = self.recorded_table_call(name, args, || write(WriteTarget::of(table))).await?;
            self.job_record_write(job, table, &label, &outcome).await?;
            return Ok(outcome);
        }
        self.job_write_with_its_record(job, table, name, &label, |inside| self.recorded_table_call(name, args, || write(inside))).await
    }

    /// An operation answered from a record, as the trace shows it: the
    /// call and the outcome it was given, with no time in the database.
    fn served_table_call(&self, name: &str, args: Vec<J>, outcome: J) -> J {
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall { ts_ms: now_ms(), run_id: self.tracer.run_id().to_string(), tool: name.to_string(), args });
            self.tracer.emit(TraceEvent::ToolResult { ts_ms: now_ms(), run_id: self.tracer.run_id().to_string(), tool: name.to_string(), result: outcome.clone() });
        }
        outcome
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
