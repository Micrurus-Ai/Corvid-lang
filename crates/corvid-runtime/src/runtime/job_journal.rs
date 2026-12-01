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

impl DurableJobContext {
    /// The journal's name for this call: its kind, a fingerprint of what it
    /// is, and its occurrence among identical calls in this attempt.
    fn call_label(&self, kind: &str, identity: &Value) -> String {
        let fingerprint = corvid_models::sha256_hex(json!({ "kind": kind, "identity": identity }).to_string().as_bytes());
        let mut counts = self.conversation_counts.lock().unwrap();
        let occurrence = counts.entry(format!("call:{fingerprint}")).or_default();
        *occurrence += 1;
        format!("call/{kind}/{fingerprint}/{occurrence}")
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
    pub(super) fn journal_lookup(&self, kind: &str, identity: Value) -> Result<Journaled, RuntimeError> {
        if ALREADY_JOURNALED.try_with(|_| ()).is_ok() || self.replay_source()?.is_some() {
            return Ok(Journaled::Off);
        }
        let Some(job) = self.durable_job() else { return Ok(Journaled::Off) };
        let label = job.call_label(kind, &identity);
        Ok(match job.recorded(&label)? {
            Some(result) => Journaled::Served(result),
            None => Journaled::Record(label),
        })
    }

    /// Record a call's result under the label [`Runtime::journal_lookup`]
    /// gave.
    pub(super) fn journal_record(&self, label: &str, result: &Value) -> Result<(), RuntimeError> {
        match self.durable_job() {
            Some(job) => job.record(label, result),
            None => Ok(()),
        }
    }
}
