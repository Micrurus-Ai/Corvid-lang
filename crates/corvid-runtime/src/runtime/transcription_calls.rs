//! `scribe.transcribe(audio)` on a declared model that `transcribes: true`
//! (AI breadth B1): the recording goes to the model's provider, and the
//! transcript comes back as the same `Segment`s a local speech model
//! streams.
//!
//! It is recorded as a local transcript is (see `speech_calls`): a
//! `model_call` named `scribe.transcribe` with the model's identity, the
//! provider and its id hashed as an embedding model's are, and the
//! recording's SHA-256 and length, never the audio itself; then one
//! `model_result`, `{"segments": [...], "end": "complete" | "error"}`. A
//! replay serves the recorded segments, or the recorded failure, without
//! calling the provider; other audio, or another model, diverges.
//!
//! Each segment's start and end are the provider's. A provider answer with
//! no segment times is refused by name, never turned into one segment with
//! made-up times.

use std::sync::Arc;

use corvid_trace_schema::TraceEvent;
use futures::future::BoxFuture;

use super::speech_calls::{replayed, AudioInput, TranscriptSegment, TranscriptStream};
use super::Runtime;
use crate::errors::RuntimeError;
use crate::replay::ReplayedModelCall;
use crate::tracing::now_ms;

/// The provider that turns a recording into timed segments.
pub trait Transcriber: Send + Sync {
    fn transcribe<'a>(&'a self, audio: &'a AudioInput) -> BoxFuture<'a, Result<Vec<TranscriptSegment>, String>>;
}

/// A declared transcription model: its provider, the provider's id for
/// it, and the transcriber that calls it.
pub struct TranscriptionModel {
    pub provider: String,
    pub model_id: String,
    /// `None` when the provider's key is unset, or Corvid does not yet
    /// transcribe with that provider; a call then fails by name.
    pub transcriber: Option<Arc<dyn Transcriber>>,
}

impl Runtime {
    /// Make the model the program declares as `name` a transcription model
    /// its `transcribe` calls reach. A transcriber already set for the
    /// name, as a test sets one, is kept.
    pub fn register_transcription_model(&self, name: &str, provider: &str, model_id: &str) {
        let mut models = self.transcription_models.write().unwrap();
        if models.get(name).is_some_and(|model| model.transcriber.is_some()) {
            return;
        }
        let transcriber = match provider {
            "openai" => crate::llm::providers::provider_named("openai")
                .and_then(|provider| provider.key_from_env())
                .map(|key| Arc::new(OpenAiTranscriber::new(key, model_id)) as Arc<dyn Transcriber>),
            _ => None,
        };
        models.insert(name.to_string(), Arc::new(TranscriptionModel { provider: provider.to_string(), model_id: model_id.to_string(), transcriber }));
    }

    /// Answer the transcription model `name` with `transcriber`, as a test
    /// does against a fake server.
    pub fn set_transcriber(&self, name: &str, provider: &str, model_id: &str, transcriber: Arc<dyn Transcriber>) {
        self.transcription_models.write().unwrap().insert(
            name.to_string(),
            Arc::new(TranscriptionModel { provider: provider.to_string(), model_id: model_id.to_string(), transcriber: Some(transcriber) }),
        );
    }

    /// Transcribe `audio` with the declared model `name`. See the module
    /// docs.
    pub async fn transcribe_hosted(&self, name: &str, audio: AudioInput) -> Result<TranscriptStream, RuntimeError> {
        let label = format!("{name}.transcribe");
        let failed = |message: String| RuntimeError::AdapterFailed { adapter: label.clone(), message };
        let model = self
            .transcription_models
            .read()
            .unwrap()
            .get(name)
            .cloned()
            .ok_or_else(|| failed(format!("the model `{name}` was not registered as a transcription model")))?;
        let identity = crate::embedding_column::model_identity(&model.provider, &model.model_id);
        let inputs = vec![serde_json::json!({ "audio_sha256": audio.sha256, "bytes": audio.bytes.len() })];
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                format: "transcription".to_string(),
                sha256: identity.clone(),
                inputs: inputs.clone(),
                backend: Some(format!("{}:{}", model.provider, model.model_id)),
            });
        }
        let started = std::time::Instant::now();
        let live = || async {
            let transcriber = model.transcriber.as_ref().ok_or_else(|| missing_transcriber(name, &model))?;
            Ok::<_, RuntimeError>(transcriber.transcribe(&audio).await)
        };
        let answer = match self.replay_source()? {
            None => live().await?,
            Some(replay) => match replay.replay_model_stream(&label, &identity, &inputs)? {
                ReplayedModelCall::Served(recorded) => return replayed(&label, recorded),
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let fresh = live().await?;
                    replay.compare_model_outputs(step, &label, recorded, vec![record(&fresh)]);
                    fresh
                }
            },
        };
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                outputs: vec![record(&answer)],
                latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            });
        }
        let items: Vec<Result<TranscriptSegment, RuntimeError>> = match answer {
            Ok(segments) => segments.into_iter().map(Ok).collect(),
            Err(message) => vec![Err(failed(message))],
        };
        Ok(Box::pin(futures::stream::iter(items)))
    }
}

/// The trace's record of a transcript, as a local one is recorded.
fn record(answer: &Result<Vec<TranscriptSegment>, String>) -> serde_json::Value {
    match answer {
        Ok(segments) => serde_json::json!({ "segments": segments.iter().map(TranscriptSegment::to_json).collect::<Vec<_>>(), "end": "complete" }),
        Err(message) => serde_json::json!({ "segments": [], "end": "error", "error": message }),
    }
}

/// Why a transcription model cannot be called: its provider's key is
/// unset, or Corvid does not yet transcribe with that provider.
fn missing_transcriber(name: &str, model: &TranscriptionModel) -> RuntimeError {
    match crate::llm::providers::provider_named(&model.provider) {
        Some(provider) if model.provider == "openai" => RuntimeError::ModelKeyMissing {
            model: name.to_string(),
            provider: provider.name.to_string(),
            key_vars: provider.key_vars.iter().map(|var| var.to_string()).collect(),
        },
        _ => RuntimeError::AdapterFailed {
            adapter: format!("{name}.transcribe"),
            message: format!("Corvid transcribes with OpenAI models for now, not `{}`", model.provider),
        },
    }
}

/// The audio's media type, read from its bytes, when it is one the
/// application contract accepts for an `Upload<Audio>`; the provider is
/// told the matching file name, since it reads the format from it.
pub fn audio_media_type(bytes: &[u8]) -> Option<&'static str> {
    let media = if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE".as_slice()) {
        "audio/wav"
    } else if bytes.starts_with(b"OggS") {
        "audio/ogg"
    } else if bytes.starts_with(b"fLaC") {
        "audio/flac"
    } else if bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0) {
        "audio/mpeg"
    } else {
        return None;
    };
    // The contract is the one list of audio an application accepts.
    corvid_abi::app_contract::default_mime_for_format("Audio").iter().any(|accepted| accepted == media).then_some(media)
}

fn file_name_for(media: &str) -> &'static str {
    match media {
        "audio/wav" => "audio.wav",
        "audio/ogg" => "audio.ogg",
        "audio/flac" => "audio.flac",
        _ => "audio.mp3",
    }
}

/// OpenAI's transcription endpoint, asked for each segment's times.
pub struct OpenAiTranscriber {
    api_key: String,
    model: String,
    base_url: String,
    client: reqwest::Client,
}

impl OpenAiTranscriber {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: model.into(),
            base_url: crate::rag::OPENAI_EMBEDDING_BASE.to_string(),
            client: reqwest::Client::builder().timeout(std::time::Duration::from_secs(600)).build().unwrap_or_default(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }
}

impl Transcriber for OpenAiTranscriber {
    fn transcribe<'a>(&'a self, audio: &'a AudioInput) -> BoxFuture<'a, Result<Vec<TranscriptSegment>, String>> {
        Box::pin(async move {
            let media = audio_media_type(&audio.bytes).ok_or_else(|| {
                format!("the recording is not audio a transcription model reads: send {}", corvid_abi::app_contract::default_mime_for_format("Audio").join(", "))
            })?;
            let file = reqwest::multipart::Part::bytes(audio.bytes.to_vec())
                .file_name(file_name_for(media))
                .mime_str(media)
                .map_err(|error| error.to_string())?;
            let form = reqwest::multipart::Form::new()
                .text("model", self.model.clone())
                .text("response_format", "verbose_json")
                .text("timestamp_granularities[]", "segment")
                .part("file", file);
            let url = format!("{}/v1/audio/transcriptions", self.base_url.trim_end_matches('/'));
            let response = self
                .client
                .post(&url)
                .header("Authorization", format!("Bearer {}", self.api_key))
                .multipart(form)
                .send()
                .await
                .map_err(|error| format!("the request to the provider failed: {error}"))?;
            let status = response.status();
            let body = response.text().await.map_err(|error| format!("reading the provider's answer failed: {error}"))?;
            if !status.is_success() {
                return Err(format!("the provider answered HTTP {status}: {body}"));
            }
            segments_from_answer(&body)
        })
    }
}

/// The segments of OpenAI's `verbose_json` answer, each `{start, end,
/// text}` in seconds. An answer with no segment times is refused: the
/// model gives only text, which a `Segment` cannot hold honestly.
fn segments_from_answer(body: &str) -> Result<Vec<TranscriptSegment>, String> {
    let answer: serde_json::Value = serde_json::from_str(body).map_err(|error| format!("the provider's answer is not JSON: {error}"))?;
    let Some(segments) = answer.get("segments").and_then(serde_json::Value::as_array) else {
        return Err(
            "the provider answered without segment times; `transcribe` gives each segment's start and end, so use a model that reports them, such as `whisper-1`"
                .to_string(),
        );
    };
    let millis = |segment: &serde_json::Value, field: &str| -> Result<u64, String> {
        let seconds = segment.get(field).and_then(serde_json::Value::as_f64).ok_or_else(|| format!("a segment has no `{field}` time"))?;
        if !seconds.is_finite() || seconds < 0.0 || seconds > (u64::MAX / 1000) as f64 {
            return Err(format!("a segment's `{field}` time {seconds} is not a time in the recording"));
        }
        Ok((seconds * 1000.0).round() as u64)
    };
    segments
        .iter()
        .map(|segment| {
            let start_ms = millis(segment, "start")?;
            let end_ms = millis(segment, "end")?;
            if end_ms < start_ms {
                return Err(format!("a segment ends at {end_ms} ms, before it starts at {start_ms} ms"));
            }
            let text = segment.get("text").and_then(serde_json::Value::as_str).ok_or("a segment has no text")?;
            Ok(TranscriptSegment { start_ms, end_ms, text: text.trim().to_string() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_read_in_milliseconds_and_an_answer_without_times_is_refused() {
        let body = r#"{"text":"hello there","segments":[{"start":0.0,"end":1.25,"text":" hello"},{"start":1.25,"end":2.5,"text":" there"}]}"#;
        assert_eq!(
            segments_from_answer(body).unwrap(),
            vec![
                TranscriptSegment { start_ms: 0, end_ms: 1250, text: "hello".into() },
                TranscriptSegment { start_ms: 1250, end_ms: 2500, text: "there".into() },
            ]
        );
        assert!(segments_from_answer(r#"{"text":"hello"}"#).unwrap_err().contains("without segment times"));
        assert!(segments_from_answer(r#"{"segments":[{"start":2.0,"end":1.0,"text":"x"}]}"#).unwrap_err().contains("before it starts"));
        assert!(segments_from_answer(r#"{"segments":[{"start":-1.0,"end":1.0,"text":"x"}]}"#).unwrap_err().contains("not a time"));
    }

    #[test]
    fn audio_is_recognised_from_its_bytes_as_the_contract_lists_it() {
        assert_eq!(audio_media_type(b"RIFF\0\0\0\0WAVEfmt "), Some("audio/wav"));
        assert_eq!(audio_media_type(b"OggS\0"), Some("audio/ogg"));
        assert_eq!(audio_media_type(b"fLaC\0"), Some("audio/flac"));
        assert_eq!(audio_media_type(b"ID3\x04"), Some("audio/mpeg"));
        assert_eq!(audio_media_type(&[0xFF, 0xFB, 0x90]), Some("audio/mpeg"));
        assert_eq!(audio_media_type(b"%PDF-1.7"), None);
        for media in ["audio/wav", "audio/ogg", "audio/flac", "audio/mpeg"] {
            assert!(corvid_abi::app_contract::default_mime_for_format("Audio").iter().any(|accepted| accepted == media), "{media}");
        }
    }
}
