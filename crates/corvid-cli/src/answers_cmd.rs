//! `corvid run --live --record` (B21 F2): keep a run's model answers.
//!
//! The run's trace already records what each prompt sent (`LlmCall`'s
//! rendered text) and what came back (`LlmResult`), so the answers are
//! taken from it rather than from a second recorder. Each new answer is
//! appended to `answers/<prompt>.jsonl`, in the form
//! `corvid_runtime::llm::recorded` reads. An answer already recorded for
//! the same question is kept, never duplicated. The trace redacts
//! secrets, so a prompt that sent one is recorded with `<redacted>` and
//! will ask to be recorded again rather than keep a secret on disk.

use anyhow::{Context, Result};
use corvid_runtime::llm::recorded::{Question, RecordedAnswers};
use corvid_runtime::trace_switch::Recording;
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Refuse `--record` before the run when recording is off: the answers are
/// taken from the run's trace, and the run asks a model that costs money.
/// The project's `.env` is read first, as the run reads it.
pub(crate) fn refuse_without_a_trace(source: &Path) -> Result<()> {
    corvid_driver::load_run_environment(source);
    corvid_runtime::trace_switch::refuse_when_off("`corvid run --record`").map_err(corvid_driver::refused::refused)
}

/// Record the answers from the most recent run of `source`.
pub(crate) fn record_from_last_run(source: &Path) -> Result<()> {
    let recording = Recording::from_environment().map_err(corvid_driver::refused::refused)?;
    // The run is where it was recorded: in the file the environment names,
    // or in the newest file of the project's folder.
    let trace = match recording.file() {
        Some(file) => Some(file.to_path_buf()),
        None => latest_trace(&corvid_driver::trace_dir_for(source)),
    }
    .context("`--record` found no trace of the run; the run must write one")?;
    let mut events = read_events_from_path(&trace).with_context(|| format!("reading `{}`", trace.display()))?;
    // A named file may hold earlier runs before this one.
    if let Some(last) = events.last().map(|event| event.run_id().to_string()) {
        events.retain(|event| event.run_id() == last);
    }
    let dir = corvid_driver::answers_dir_for(source).map_err(anyhow::Error::msg)?;
    let recorded = record_answers(&events, &dir)?;
    match recorded {
        0 => println!("no new model answers to record"),
        n => println!("recorded {n} model answer(s) in `{}`", dir.display()),
    }
    Ok(())
}

/// Append each answer in `events` not already in `dir`. Returns how many
/// were added.
fn record_answers(events: &[TraceEvent], dir: &Path) -> Result<usize> {
    // What each prompt asked, in order, waiting for its result.
    let mut asked: HashMap<&str, Vec<Option<Question>>> = HashMap::new();
    let mut by_prompt: HashMap<String, Vec<(Question, serde_json::Value)>> = HashMap::new();
    for event in events {
        match event {
            TraceEvent::LlmCall { prompt, rendered: Some(rendered), args, .. } => asked
                .entry(prompt.as_str())
                .or_default()
                .push(Question::of_recorded_call(rendered, args)),
            TraceEvent::LlmResult { prompt, result, .. } => {
                if let Some(question) = asked.get_mut(prompt.as_str()).and_then(|q| (!q.is_empty()).then(|| q.remove(0))) {
                    match question {
                        Some(question) => by_prompt.entry(prompt.clone()).or_default().push((question, result.clone())),
                        None => println!("an answer of `{prompt}` was not recorded: a message in its conversation holds a line that itself reads as a message, such as `[user] ...`; run again without `--live` for the line to paste"),
                    }
                }
            }
            _ => {}
        }
    }
    let mut added = 0;
    for (prompt, answers) in by_prompt {
        std::fs::create_dir_all(dir).with_context(|| format!("creating `{}`", dir.display()))?;
        let path = RecordedAnswers::file_for(dir, &prompt);
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let known: std::collections::HashSet<Question> = existing
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter_map(|entry| Question::of_line(&entry))
            .collect();
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("opening `{}`", path.display()))?;
        let mut seen = known;
        for (question, answer) in answers {
            if seen.insert(question.clone()) {
                writeln!(file, "{}", question.line(&answer))?;
                added += 1;
            }
        }
    }
    Ok(added)
}

/// The most recently written trace file in `dir`.
fn latest_trace(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(prompt: &str, rendered: &str) -> TraceEvent {
        TraceEvent::LlmCall {
            output_type: None,
            ts_ms: 1,
            run_id: "r".into(),
            prompt: prompt.into(),
            model: None,
            model_version: None,
            rendered: Some(rendered.into()),
            args: vec![],
            sampling: None,
            output_schema: None,
        }
    }

    fn result(prompt: &str, value: serde_json::Value) -> TraceEvent {
        TraceEvent::LlmResult {
            ts_ms: 2,
            run_id: "r".into(),
            prompt: prompt.into(),
            model: None,
            model_version: None,
            result: value,
            chunk_boundaries: None,
            engine: None,
            device: None,
        }
    }

    #[test]
    fn a_runs_answers_are_kept_once_and_read_back_as_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let events = vec![
            call("summarize", "Summarize: milk"),
            result("summarize", serde_json::json!({"text": "Buy milk."})),
            call("summarize", "Summarize: bread"),
            result("summarize", serde_json::json!({"text": "Buy bread."})),
        ];
        assert_eq!(record_answers(&events, dir.path()).unwrap(), 2);
        assert_eq!(record_answers(&events, dir.path()).unwrap(), 0, "an answer is never recorded twice");
        let text = std::fs::read_to_string(dir.path().join("summarize.jsonl")).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.contains("Summarize: bread") && text.contains("Buy bread."), "{text}");
    }
}
