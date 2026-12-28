//! A call to a model that is not a prompt (an embedding, speech, an image,
//! a transcript, a reranking, a local model file's run), made once per
//! durable job: the one place such a call meets the job's journal
//! (`job_journal`). Its answer is recorded when it is made, and when the job
//! runs again an answer an earlier attempt recorded is served instead of
//! asking, and paying, again.
//!
//! The call is named as a replay matches it: by the model's name in the
//! program, the model's identity, and the inputs its trace records (a
//! recording by its SHA-256 and length, never the audio). What is recorded
//! is what the call's `model_result` holds in a trace, read back by the
//! reader a replay uses, so a job's journal and a trace cannot come to
//! differ in how they hold an answer. Only an answer is recorded: a call
//! that failed is made again.
//!
//! A run of a request held for approval (`crate::held_record`) does not
//! look these calls up: its record refuses a call it does not hold, and a
//! record written before these calls were recorded holds none of them.

use serde_json::{json, Value};

use super::job_journal::Journaled;
use super::Runtime;
use crate::errors::RuntimeError;

/// Each kind of call this module records. A new kind of paid call is added
/// here, and made through [`Runtime::paid_once`] or
/// [`Runtime::paid_lookup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaidCall {
    /// `text_small.embed(text)`.
    Embedding,
    /// `narrator.speak(text)`.
    Speech,
    /// `painter.draw(prompt)`.
    Image,
    /// `scribe.transcribe(audio)`, hosted or with an imported speech model.
    Transcription,
    /// `ranker.rerank(query, items, text)`.
    Rerank,
    /// A call to an imported model file.
    LocalModel,
}

impl PaidCall {
    /// The kind a call of this sort has in its journal label
    /// (`call/<kind>/<fingerprint>/<occurrence>`). A journal already
    /// written holds these names, so none is ever changed.
    pub(crate) fn kind(self) -> &'static str {
        match self {
            PaidCall::Embedding => "embedding",
            PaidCall::Speech => "speech",
            PaidCall::Image => "image",
            PaidCall::Transcription => "transcription",
            PaidCall::Rerank => "rerank",
            PaidCall::LocalModel => "local-model",
        }
    }
}

impl Runtime {
    /// Whether this call is journaled, and what an earlier attempt of the
    /// job recorded for it: `model` is the call's name in a trace,
    /// `identity` the model's, `inputs` what the trace records of what it
    /// was given. Off outside a durable job, in a replay, and inside a
    /// function a prompt called, whose result the prompt journals.
    pub(super) fn paid_lookup(&self, call: PaidCall, model: &str, identity: &str, inputs: &[Value]) -> Result<Journaled, RuntimeError> {
        if self.replay_source()?.is_some() {
            return Ok(Journaled::Off);
        }
        match self.durable_job() {
            Some(job) => job.lookup(call.kind(), &json!({ "model": model, "identity": identity, "inputs": inputs })),
            None => Ok(Journaled::Off),
        }
    }

    /// Record the outputs of a call [`Self::paid_lookup`] said to record,
    /// as its `model_result` holds them.
    pub(super) fn paid_record(&self, label: &str, outputs: Vec<Value>) -> Result<(), RuntimeError> {
        self.journal_record(label, &Value::Array(outputs))
    }

    /// Make the call through `live`, once per durable job. `recorded_as`
    /// gives the outputs its `model_result` holds, or `None` for an answer
    /// that is not recorded, and `read` reads an answer back from them.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn paid_once<T, Fut>(
        &self,
        call: PaidCall,
        model: &str,
        identity: &str,
        inputs: &[Value],
        recorded_as: impl Fn(&T) -> Option<Vec<Value>>,
        read: impl Fn(Vec<Value>) -> Result<T, RuntimeError>,
        live: impl FnOnce() -> Fut,
    ) -> Result<T, RuntimeError>
    where
        Fut: std::future::Future<Output = Result<T, RuntimeError>>,
    {
        match self.paid_lookup(call, model, identity, inputs)? {
            Journaled::Off => live().await,
            Journaled::Served(recorded) => read(recorded_outputs(model, recorded)?),
            Journaled::Record(label) => {
                let answer = live().await?;
                if let Some(outputs) = recorded_as(&answer) {
                    self.paid_record(&label, outputs)?;
                }
                Ok(answer)
            }
        }
    }
}

/// The outputs the journal holds for the call `model`.
pub(super) fn recorded_outputs(model: &str, recorded: Value) -> Result<Vec<Value>, RuntimeError> {
    match recorded {
        Value::Array(outputs) => Ok(outputs),
        _ => Err(RuntimeError::Other(format!("the job's recorded answer to `{model}` is unreadable: it is not a list of outputs"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY_KIND: [PaidCall; 6] =
        [PaidCall::Embedding, PaidCall::Speech, PaidCall::Image, PaidCall::Transcription, PaidCall::Rerank, PaidCall::LocalModel];

    /// The names a journal already written holds. One that changes here
    /// would leave a job started before the change paying again.
    #[test]
    fn each_kind_keeps_the_name_journals_hold_and_shares_none() {
        let names: Vec<&str> = EVERY_KIND.iter().map(|call| call.kind()).collect();
        assert_eq!(names, ["embedding", "speech", "image", "transcription", "rerank", "local-model"]);
        // `model` and `tool` name a prompt's and a tool's calls.
        for taken in ["model", "tool"] {
            assert!(!names.contains(&taken), "`{taken}` names another kind of call");
        }
    }

    /// Every file of the runtime that records a `model_call` makes the
    /// call through this module, so a new kind of call to a model cannot
    /// be added that a retried job pays for twice. The one exception runs
    /// a tokenizer in-process: it reaches no provider and gives the same
    /// answer each time, in less time than reading it back would take.
    #[test]
    fn every_recorded_model_call_goes_through_the_jobs_record() {
        const NOT_PAID: [&str; 1] = ["tokenizer_calls.rs"];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("runtime");
        let mut checked = Vec::new();
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".rs") || name == "paid_calls.rs" {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            if !source.contains("TraceEvent::ModelCall {") {
                continue;
            }
            let through_the_record = source.contains(".paid_once(") || source.contains(".paid_lookup(");
            assert_eq!(
                through_the_record,
                !NOT_PAID.contains(&name.as_str()),
                "`{name}` records a model call: make the call through `Runtime::paid_once`, so a job that runs again does not make it again"
            );
            checked.push(name);
        }
        checked.sort();
        assert_eq!(
            checked,
            ["embedding_calls.rs", "media_generation.rs", "model_calls.rs", "rerank_calls.rs", "speech_calls.rs", "tokenizer_calls.rs", "transcription_calls.rs"],
            "the files that record a model call"
        );
    }
}
