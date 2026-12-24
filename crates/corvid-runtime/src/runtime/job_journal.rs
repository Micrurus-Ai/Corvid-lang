//! The job journal (batch requests BR-1): inside a durable job, every model
//! and tool call's result is recorded as a checkpoint, and when the job runs
//! again, from the start, as a resumed job does, each recorded result is
//! served instead of calling again. A resumed job then repeats no paid call
//! and no side effect.
//!
//! A call is named by what it is and how many times the same call came
//! before it in this attempt (`call/<kind>/<fingerprint>/<occurrence>`), so
//! a reordering of other calls does not move it. Two layers never journal
//! one call: a function-calling prompt journals its own turns and functions
//! (`interp/prompt/journal.rs`), and runs the functions inside
//! [`already_journaled`], which this journal skips; a request carrying a tool
//! turn is that prompt's, and is skipped too. Calls whose values are never
//! recorded anywhere (secrets, random tokens) are never journaled, and a
//! replay serves from its trace, not the journal.

use serde_json::{json, Value};

use super::{DurableJobContext, Runtime};
use crate::errors::RuntimeError;
use crate::queue::JobCheckpointKind;

tokio::task_local! {
    static ALREADY_JOURNALED: ();
}

/// Run `future` with its model and tool calls left out of the job journal,
/// because the caller journals their results itself.
pub async fn already_journaled<F: std::future::Future>(future: F) -> F::Output {
    ALREADY_JOURNALED.scope((), future).await
}

/// The name of one call, in a job's journal and in a held request's record
/// (`crate::held_record`) alike: its kind, a fingerprint of what it is,
/// and its occurrence among identical calls in this run, counted in
/// `counts`.
pub(crate) fn call_label(counts: &std::sync::Mutex<std::collections::HashMap<String, u64>>, kind: &str, identity: &Value) -> String {
    let fingerprint = corvid_models::sha256_hex(json!({ "kind": kind, "identity": identity }).to_string().as_bytes());
    let mut counts = counts.lock().unwrap();
    let occurrence = counts.entry(format!("call:{fingerprint}")).or_default();
    *occurrence += 1;
    format!("call/{kind}/{fingerprint}/{occurrence}")
}

impl DurableJobContext {
    /// The journal's name for this call.
    fn call_label(&self, kind: &str, identity: &Value) -> String {
        call_label(&self.conversation_counts, kind, identity)
    }

    pub(super) fn recorded(&self, label: &str) -> Result<Option<Value>, RuntimeError> {
        let mut journal = self.journal.lock().unwrap();
        if journal.is_none() {
            let state = self.queue.resume_state(&self.job_id)?;
            *journal = Some(
                state
                    .checkpoints
                    .into_iter()
                    .filter(|checkpoint| checkpoint.kind == JobCheckpointKind::CallResult)
                    .filter_map(|checkpoint| checkpoint.payload.get("result").cloned().map(|result| (checkpoint.label, result)))
                    .collect(),
            );
        }
        Ok(journal.as_ref().and_then(|recorded| recorded.get(label).cloned()))
    }

    pub(super) fn record(&self, label: &str, result: &Value) -> Result<(), RuntimeError> {
        self.queue.record_checkpoint(&self.job_id, JobCheckpointKind::CallResult, label, json!({ "result": result }), None)?;
        if let Some(recorded) = self.journal.lock().unwrap().as_mut() {
            recorded.insert(label.to_string(), result.clone());
        }
        Ok(())
    }
}

/// One call's place in the journal: where to record it, or what was
/// recorded.
pub(super) enum Journaled {
    /// Not in a durable job, replaying, or journaled by the caller.
    Off,
    /// Recorded by an earlier attempt: serve it.
    Served(Value),
    /// Not recorded yet: call, then record under this label.
    Record(String),
}

impl Runtime {
    /// Whether this call is journaled, and if so what an earlier attempt
    /// recorded for it.
    ///
    /// Outside a durable job, a run of a request held for approval looks
    /// its calls up in the request's record (`crate::held_record`), which
    /// may refuse a call the record does not hold. A held request has no
    /// prompt that journals its own turns, so there every call is looked
    /// up, a function-calling prompt's turns and functions included.
    pub(super) fn journal_lookup(&self, kind: &str, identity: Value) -> Result<Journaled, RuntimeError> {
        if self.replay_source()?.is_some() {
            return Ok(Journaled::Off);
        }
        if let Some(job) = self.durable_job() {
            if ALREADY_JOURNALED.try_with(|_| ()).is_ok() {
                return Ok(Journaled::Off);
            }
            let label = job.call_label(kind, &identity);
            return Ok(match job.recorded(&label)? {
                Some(result) => Journaled::Served(result),
                None => Journaled::Record(label),
            });
        }
        match self.held_record() {
            Some(record) => self.held_lookup(record, kind, &identity, &call_named(kind, &identity)),
            None => Ok(Journaled::Off),
        }
    }

    /// Look a call up in the held request's record, and say in the trace
    /// that a call was served from it, not made.
    pub(super) fn held_lookup(&self, record: &crate::held_record::HeldRecord, kind: &str, identity: &Value, call: &str) -> Result<Journaled, RuntimeError> {
        Ok(match record.look_up(kind, identity, call)? {
            crate::held_record::Looked::Served(result) => {
                self.emit_host_event(crate::held_record::SERVED_EVENT, json!({ "call": call }));
                Journaled::Served(result)
            }
            crate::held_record::Looked::Record(label) => Journaled::Record(label),
        })
    }

    /// Whether a function-calling prompt's own turns are looked up here:
    /// in a held request's run, where no prompt journals its own turns.
    pub(super) fn journals_prompt_turns(&self) -> bool {
        self.durable_job().is_none() && self.held_record().is_some()
    }

    /// Record a call's result under the label [`Runtime::journal_lookup`]
    /// gave.
    pub(super) fn journal_record(&self, label: &str, result: &Value) -> Result<(), RuntimeError> {
        if let Some(job) = self.durable_job() {
            return job.record(label, result);
        }
        match self.held_record() {
            Some(record) => record.record(label, result),
            None => Ok(()),
        }
    }
}

/// A looked-up call as a person reads it: the tool, prompt or table
/// operation it is.
fn call_named(kind: &str, identity: &Value) -> String {
    let name = identity.get("tool").or_else(|| identity.get("prompt")).and_then(Value::as_str);
    match (kind, name) {
        ("model", Some(prompt)) => format!("the prompt `{prompt}`"),
        (_, Some(name)) => format!("`{}`", name.strip_prefix("table:").unwrap_or(name)),
        _ => format!("a {kind} call"),
    }
}
