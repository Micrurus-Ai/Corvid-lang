//! Recorded answers (first run without an API key, B21 F1).
//!
//! A project's `answers/<prompt>.jsonl` holds, for each prompt, the reply
//! a model gave to each input it was asked. Each line is
//! `{"asked": "<the text the prompt sent>", "answer": <the reply>}`.
//! With answers recorded, a program's model calls are served from these
//! files: offline, with no account and no cost.
//!
//! An answer is keyed by the prompt's name and the text it rendered for
//! the model (or its messages, for a multi-message prompt). That is what a
//! model's answer depends on, so any program asking the same question
//! gets the same answer however the code around it changes. A replay
//! answers only the exact run it recorded.
//!
//! A question with no recorded answer is refused by name, never guessed.
//! The reply goes back through the normal path, so the prompt's declared
//! return type decodes it exactly as it would a live model's.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use futures::future::BoxFuture;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The adapter's name, which the trace records as the model that answered.
pub const RECORDED_ANSWERS: &str = "recorded-answers";

/// Model calls served from a project's recorded answers.
pub struct RecordedAnswers {
    dir: PathBuf,
    /// Each prompt's answers, read from its file the first time it is asked.
    loaded: Mutex<HashMap<String, HashMap<String, serde_json::Value>>>,
}

impl RecordedAnswers {
    /// Answers read from `dir`, one `<prompt>.jsonl` per prompt.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into(), loaded: Mutex::new(HashMap::new()) }
    }

    /// The file a prompt's answers are kept in.
    pub fn file_for(dir: &Path, prompt: &str) -> PathBuf {
        dir.join(format!("{prompt}.jsonl"))
    }

    /// What a call asked: its rendered text, or for a multi-message prompt
    /// each message's role and text. The one key both reading and
    /// recording use. A message carrying an image is refused: an image is
    /// not yet part of the key, so serving an answer recorded for another
    /// image would be a wrong answer, not a missing one.
    pub fn asked(req: &LlmRequestRef<'_>) -> Result<String, RuntimeError> {
        if req.messages.is_empty() {
            return Ok(Self::normalized(req.rendered));
        }
        if req.messages.iter().any(|message| !message.images.is_empty()) {
            return Err(RuntimeError::Other(format!(
                "prompt `{}` sends an image, which recorded answers cannot key yet; answer it live with `corvid run --live`",
                req.prompt
            )));
        }
        let messages: Vec<serde_json::Value> = req
            .messages
            .iter()
            .map(|message| serde_json::json!({ "role": message.role, "content": message.content }))
            .collect();
        Ok(serde_json::Value::Array(messages).to_string())
    }

    /// A prompt's rendered text as an answer is keyed: each line without
    /// its surrounding spaces, and no blank lines at either end. A
    /// template's indentation and line breaks around it change nothing a
    /// model is asked, so re-indenting a prompt keeps its answers.
    /// Recording keys answers with this too.
    pub fn normalized(rendered: &str) -> String {
        rendered.lines().map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string()
    }

    fn answer(&self, prompt: &str, asked: &str) -> Result<Option<serde_json::Value>, RuntimeError> {
        let mut loaded = self.loaded.lock().map_err(|_| RuntimeError::Other("the recorded answers are unusable".into()))?;
        if !loaded.contains_key(prompt) {
            loaded.insert(prompt.to_string(), read_answers(&Self::file_for(&self.dir, prompt))?);
        }
        Ok(loaded.get(prompt).and_then(|answers| answers.get(asked)).cloned())
    }
}

/// A prompt's recorded answers, by what was asked. A missing file holds
/// none; a line that is not an answer is refused with its line number.
fn read_answers(path: &Path) -> Result<HashMap<String, serde_json::Value>, RuntimeError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(e) => return Err(RuntimeError::Other(format!("cannot read recorded answers `{}`: {e}", path.display()))),
    };
    let mut answers = HashMap::new();
    for (index, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let refused = || RuntimeError::Other(format!(
            "`{}` line {}: a recorded answer is `{{\"asked\": \"...\", \"answer\": ...}}`",
            path.display(),
            index + 1
        ));
        let entry: serde_json::Value = serde_json::from_str(line).map_err(|_| refused())?;
        let asked = entry.get("asked").and_then(|v| v.as_str()).ok_or_else(refused)?;
        let answer = entry.get("answer").cloned().ok_or_else(refused)?;
        answers.insert(asked.to_string(), answer);
    }
    Ok(answers)
}

impl LlmAdapter for RecordedAnswers {
    /// A run that chose it asks no model, so it answers before local models.
    fn precedes_local_models(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        RECORDED_ANSWERS
    }

    /// Every model: with recorded answers chosen, no call reaches a provider.
    fn handles(&self, _model: &str) -> bool {
        true
    }

    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let asked = Self::asked(req)?;
            match self.answer(req.prompt, &asked)? {
                Some(value) => Ok(LlmResponse {
                    value,
                    usage: TokenUsage::default(),
                    confidence: None,
                    calibration: None,
                    chunk_boundaries: None,
                    engine: None,
                    device: None,
                }),
                None => Err(RuntimeError::Other(format!(
                    "prompt `{}` has no recorded answer for what it asked; record one with `corvid run --live --record`, which asks a model once and keeps its answer in `{}`",
                    req.prompt,
                    Self::file_for(&self.dir, req.prompt).display()
                ))),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::SamplingParams;

    fn request<'a>(prompt: &'a str, rendered: &'a str) -> LlmRequestRef<'a> {
        LlmRequestRef {
            cache_point: None,
            declared_in: None,
            tool_turn: None,
            prompt,
            model: "",
            rendered,
            args: &[],
            output_schema: None,
            sampling: SamplingParams::default(),
            messages: &[],
        }
    }

    #[tokio::test]
    async fn a_recorded_answer_is_served_and_a_new_question_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("summarize.jsonl"),
            "{\"asked\": \"Summarize: milk\", \"answer\": {\"text\": \"Buy milk.\", \"urgent\": false}}\n",
        )
        .unwrap();
        let answers = RecordedAnswers::new(dir.path());
        let reply = answers.call(&request("summarize", "Summarize: milk")).await.unwrap();
        assert_eq!(reply.value, serde_json::json!({"text": "Buy milk.", "urgent": false}));
        assert_eq!(reply.usage.prompt_tokens + reply.usage.completion_tokens, 0, "a recorded answer costs nothing");

        let new_question = answers.call(&request("summarize", "Summarize: bread")).await.unwrap_err().to_string();
        assert!(new_question.contains("`summarize`") && new_question.contains("--live --record"), "{new_question}");
        let no_file = answers.call(&request("translate", "Bonjour")).await.unwrap_err().to_string();
        assert!(no_file.contains("translate.jsonl"), "{no_file}");
    }

    #[tokio::test]
    async fn a_line_that_is_not_an_answer_is_refused_with_its_number() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("summarize.jsonl"), "{\"asked\": \"a\", \"answer\": 1}\nnot json\n").unwrap();
        let refused = RecordedAnswers::new(dir.path()).call(&request("summarize", "a")).await.unwrap_err().to_string();
        assert!(refused.contains("line 2"), "{refused}");
    }
}
