//! A function-calling prompt's own journal in a durable job: each turn and
//! each function's result, replayed in order when the job resumes.

use crate::llm::LlmResponse;
use crate::queue::{JobCheckpoint, JobCheckpointKind};
use crate::runtime::DurableJobContext;
use serde_json::{json, Value};
use std::collections::VecDeque;

/// Replay saved results in invocation order. A partial parallel-call batch
/// leaves its assistant message in each committed result, so the remaining
/// calls can finish before the next request to the provider.
///
/// A conversation is named by a fingerprint of its first request only. A
/// `with repair N` retry is more turns of the same conversation, after the
/// refused answer, under the same name: the first turn written after a
/// retry begins carries the reply it retries (`"retry_of"`), so a resumed
/// conversation knows its saved answer was refused and goes on past it.
/// Nothing in a saved turn holds the words saying why the reply was
/// refused, so a job resumed by a release that words a refusal differently
/// is served its retry. A job an earlier release saved holds no retry
/// turns: that release sent its retry as an ordinary model call, which
/// [`ConversationJournal::earlier_retry`] reads from the job's call journal.
pub(crate) struct ConversationJournal {
    job: DurableJobContext,
    label: String,
    saved: VecDeque<JobCheckpoint>,
    next: u64,
    steps: Option<u64>,
    calls: Option<u64>,
    /// Whether turns are written under the name both engines give
    /// (`"named": "source"` in each payload), or go on under a name an
    /// earlier release gave.
    named_by_source: bool,
    /// Whether the job held turns of this conversation when it opened: a
    /// resumed conversation, which an earlier release may have saved.
    resumed: bool,
    /// The reply a retry that has begun and written nothing yet retries:
    /// the next turn written carries it.
    retry_of: Option<Value>,
}

/// The mark the first turn written after a retry begins carries: the
/// refused reply it retries.
const RETRY_OF: &str = "retry_of";

/// The model that gave a turn's reply when the call moved to it from the
/// one it was sent to (`fall_back_to`).
const ANSWERED_BY: &str = "answered_by";

/// The mark each turn written under the name both engines give carries, so
/// native code can tell a conversation an earlier release saved.
const NAMED_BY_SOURCE: &str = "source";

impl ConversationJournal {
    /// Open the conversation named `fingerprint`. When it holds nothing and
    /// `earlier` (the name an earlier release gave it) holds turns, it goes
    /// on under that name to its end, reading and writing, so one
    /// conversation is never split across two names. With no `earlier`
    /// (native code, which cannot give one), a job that holds a turn an
    /// earlier release wrote is refused: resuming it here would ask the
    /// model again.
    pub(crate) fn open(job: &DurableJobContext, fingerprint: String, earlier: Option<String>) -> Result<Self, String> {
        let label = job.conversation_label(fingerprint);
        let earlier_label = earlier.map(|fingerprint| job.conversation_label(fingerprint));
        let snapshot = job
            .queue
            .resume_state(&job.job_id)
            .map_err(|e| e.to_string())?;
        let steps = snapshot.remaining_steps();
        let calls = snapshot.remaining_tool_calls();
        let under = |name: &str| snapshot.checkpoints.iter().filter(|c| c.label == name).cloned().collect::<VecDeque<_>>();
        let mut saved = under(&label);
        let mut opened = (label, true);
        if saved.is_empty() {
            match earlier_label {
                Some(earlier_label) => {
                    let earlier_saved = under(&earlier_label);
                    if !earlier_saved.is_empty() {
                        saved = earlier_saved;
                        opened = (earlier_label, false);
                    }
                }
                None if snapshot.checkpoints.iter().any(saved_by_an_earlier_release) => {
                    return Err(super::SAVED_BY_AN_EARLIER_RELEASE.into());
                }
                None => {}
            }
        }
        let (label, named_by_source) = opened;
        let resumed = !saved.is_empty();
        Ok(Self { job: job.clone(), steps, calls, next: snapshot.next_sequence, saved, label, named_by_source, resumed, retry_of: None })
    }

    /// A retry of `refused_reply` begins. When the job holds the retry's
    /// turns they come next, and must be that reply's retry; otherwise the
    /// next turn written is marked as its retry.
    pub(crate) fn retry(&mut self, refused_reply: &Value) -> Result<(), String> {
        // Between the answer and its retry the job went on: a judge's call,
        // journalled in the job's call journal, took a checkpoint. The
        // retry's turns are written after it, within what the job has left.
        let snapshot = self.job.queue.resume_state(&self.job.job_id).map_err(|e| e.to_string())?;
        self.next = snapshot.next_sequence;
        self.steps = snapshot.remaining_steps();
        self.calls = snapshot.remaining_tool_calls();
        match self.saved.front() {
            Some(next) if next.payload.get(RETRY_OF) == Some(refused_reply) => Ok(()),
            Some(_) => Err("saved retry does not match the reply it retries".into()),
            None => {
                self.retry_of = Some(refused_reply.clone());
                Ok(())
            }
        }
    }

    /// The answer an earlier release recorded for this retry, which it sent
    /// as an ordinary model call (`identity`, as that release named it in
    /// the job's call journal), when the conversation was resumed with no
    /// retry turns of its own left to serve.
    pub(crate) fn earlier_retry(&self, identity: &Value) -> Result<Option<LlmResponse>, String> {
        if !self.resumed || !self.saved.is_empty() {
            return Ok(None);
        }
        let Some(recorded) = self.job.recorded_model_call(identity).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let usage = serde_json::from_value(recorded["usage"].clone()).map_err(|e| e.to_string())?;
        Ok(Some(LlmResponse { confidence: recorded["confidence"].as_f64(), ..LlmResponse::new(recorded["response"].clone(), usage) }))
    }

    pub(crate) fn response(&mut self) -> Result<Option<LlmResponse>, String> {
        let Some(step) = self.saved.front() else {
            self.check_allowance(false)?;
            return Ok(None);
        };
        let value = step
            .payload
            .get("response")
            .ok_or("missing checkpointed model response")?
            .clone();
        let usage =
            serde_json::from_value(step.payload["usage"].clone()).map_err(|e| e.to_string())?;
        // The model that answered when the call moved to it (`fall_back_to`):
        // the turn is charged at its price again.
        let answered_by = step.payload[ANSWERED_BY].as_str().map(str::to_string);
        let confidence = step.payload["confidence"].as_f64();
        if step.kind == JobCheckpointKind::AgentStep {
            // An answer is the conversation's last turn, unless a retry of
            // it follows.
            let retried = self.saved.get(1).is_some_and(|next| next.payload.get(RETRY_OF) == Some(&value));
            if !value.is_string() || (self.saved.len() != 1 && !retried) {
                return Err("invalid final conversation checkpoint".into());
            }
            self.saved.pop_front();
        }
        Ok(Some(LlmResponse { answered_by, confidence, ..LlmResponse::new(value, usage) }))
    }

    pub(crate) fn tool_result(
        &mut self,
        response: &LlmResponse,
        id: &str,
    ) -> Result<Option<Value>, String> {
        let Some(step) = self.saved.front() else {
            self.check_allowance(true)?;
            return Ok(None);
        };
        if step.kind != JobCheckpointKind::ToolResult
            || step.payload["response"] != response.value
            || step.payload["result"]["tool_call_id"] != id
        {
            return Err("saved tool result does not match its model request".into());
        }
        Ok(Some(
            self.saved.pop_front().unwrap().payload["result"].clone(),
        ))
    }

    /// Check the whole outstanding batch before applying any of its functions.
    pub(crate) fn check_batch(&self, response: &LlmResponse, count: usize) -> Result<(), String> {
        let committed = self
            .saved
            .iter()
            .take(count)
            .take_while(|step| {
                step.kind == JobCheckpointKind::ToolResult
                    && step.payload["response"] == response.value
            })
            .count();
        let needed = (count - committed) as u64;
        if needed == 0 {
            return Ok(());
        }
        if self.calls.is_some_and(|calls| calls < needed) {
            return Err("function batch exceeds remaining job tool-call allowance".into());
        }
        if self.steps.is_some_and(|steps| steps <= needed) {
            return Err("job needs a step for each function and one for the final answer".into());
        }
        Ok(())
    }

    /// Where the conversation's turns are journaled in the job, the base of
    /// each `with batch` turn's own label (batch requests BR-6).
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn final_answer_only(&self) -> bool {
        self.calls == Some(0) || self.steps == Some(1)
    }

    fn check_allowance(&self, tool: bool) -> Result<(), String> {
        if self.steps == Some(0) {
            return Err("durable job step allowance exhausted".into());
        }
        if tool && self.steps == Some(1) {
            return Err("the final job step is reserved for the model answer".into());
        }
        if tool && self.calls == Some(0) {
            return Err("durable job tool-call allowance exhausted".into());
        }
        Ok(())
    }

    pub(crate) fn commit(
        &mut self,
        response: &LlmResponse,
        result: Option<&Value>,
    ) -> Result<(), String> {
        let kind = if result.is_some() {
            JobCheckpointKind::ToolResult
        } else {
            JobCheckpointKind::AgentStep
        };
        let mut payload = json!({"response": response.value, "usage":response.usage, "result":result});
        if let Some(model) = &response.answered_by {
            payload[ANSWERED_BY] = json!(model);
        }
        if let Some(confidence) = response.confidence {
            payload["confidence"] = json!(confidence);
        }
        if self.named_by_source {
            payload["named"] = json!(NAMED_BY_SOURCE);
        }
        if let Some(refused_reply) = &self.retry_of {
            payload[RETRY_OF] = refused_reply.clone();
        }
        self.job
            .queue
            .record_step_checkpoint(&self.job.job_id, kind, &self.label, payload, None, self.next)
            .map_err(|e| e.to_string())?;
        self.retry_of = None;
        self.next += 1;
        self.steps = self.steps.map(|n| n.saturating_sub(1));
        if result.is_some() {
            self.calls = self.calls.map(|n| n.saturating_sub(1));
        }
        Ok(())
    }
}

/// Whether `checkpoint` is a conversation's turn written by an earlier
/// release: labelled `prompt/<fingerprint>/<occurrence>` (a `with batch`
/// turn's label has more after it), a turn or a function's result, without
/// the mark the name both engines give carries.
fn saved_by_an_earlier_release(checkpoint: &JobCheckpoint) -> bool {
    let conversation = checkpoint
        .label
        .strip_prefix("prompt/")
        .is_some_and(|rest| rest.split('/').count() == 2);
    conversation
        && matches!(checkpoint.kind, JobCheckpointKind::AgentStep | JobCheckpointKind::ToolResult)
        && checkpoint.payload.get("named").and_then(Value::as_str) != Some(NAMED_BY_SOURCE)
}
