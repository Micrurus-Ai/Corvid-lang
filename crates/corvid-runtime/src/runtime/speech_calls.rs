//! Transcribing with an imported speech model (Native model inference
//! N4d): `listen.transcribe(audio)` decodes the audio in-process and
//! yields each segment as its 30-second window is decoded.
//!
//! Recording follows streamed connector calls. The `model_call` is
//! recorded when the stream opens, named `listen.transcribe`, with the
//! model's SHA-256 and the audio's SHA-256 and length, never the audio
//! itself. One `model_result` holds every segment delivered, recorded when
//! the stream ends: `{"segments": [...], "end": "complete" | "error" |
//! "cancelled", "error"?}`. A program that stops reading stops the
//! decoding, and its record is `cancelled` with the segments it read.
//! Replay yields the recorded segments, then the recorded error if there
//! was one, and never reads the weights; other audio, or a changed model,
//! diverges.
//!
//! In a durable job a transcript that ends complete is recorded whole in
//! the job's journal (`paid_calls`), and a job that runs again is given
//! its segments without decoding the audio again. One that failed, or
//! that the program stopped reading, records nothing.

use super::job_journal::Journaled;
use super::paid_calls::{recorded_outputs, PaidCall};
use super::Runtime;
use crate::replay::ReplayedModelCall;
use crate::errors::RuntimeError;
use crate::tracing::{now_ms, Tracer};
use corvid_models::WhisperModel;
use corvid_trace_schema::TraceEvent;
use futures::StreamExt;
use std::pin::Pin;
use std::sync::Arc;

/// One stretch of a transcript: where it starts and ends in the
/// recording, in milliseconds, and the words said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// The segments of a transcript, as each is decoded.
pub type TranscriptStream = Pin<Box<dyn futures::Stream<Item = Result<TranscriptSegment, RuntimeError>> + Send>>;

/// The recording to transcribe, and its SHA-256, which the trace records
/// in its place.
#[derive(Debug, Clone)]
pub struct AudioInput {
    pub bytes: Arc<[u8]>,
    pub sha256: String,
}

impl TranscriptSegment {
    pub(super) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "start_ms": self.start_ms, "end_ms": self.end_ms, "text": self.text })
    }

    fn from_json(value: &serde_json::Value) -> Option<Self> {
        Some(Self {
            start_ms: value.get("start_ms")?.as_u64()?,
            end_ms: value.get("end_ms")?.as_u64()?,
            text: value.get("text")?.as_str()?.to_string(),
        })
    }
}

impl Runtime {
    /// Transcribe `audio` with the speech model `file`, named `model` in
    /// the program. See the module docs.
    pub async fn transcribe(&self, model: &str, file: Arc<WhisperModel>, audio: AudioInput) -> Result<TranscriptStream, RuntimeError> {
        let label = format!("{model}.transcribe");
        let identity = file.identity().clone();
        let inputs = vec![serde_json::json!({ "audio_sha256": audio.sha256, "bytes": audio.bytes.len() })];
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                format: identity.format.name().to_string(),
                sha256: identity.sha256.clone(),
                inputs: inputs.clone(),
                backend: None,
            });
        }
        if let Some(replay) = self.replay_source()? {
            match replay.replay_model_stream(&label, &identity.sha256, &inputs)? {
                ReplayedModelCall::Served(recorded) => return replayed(&label, recorded),
                // Differential replay transcribes again; when the stream
                // ends its segments are compared with the recording's.
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let mut recording = Recording::new(self.tracer.clone(), label.clone());
                    recording.compare = Some((self.clone(), step, recorded));
                    return Ok(live(label, file, audio, recording));
                }
            }
        }
        let mut recording = Recording::new(self.tracer.clone(), label.clone());
        match self.paid_lookup(PaidCall::Transcription, &label, &identity.sha256, &inputs)? {
            Journaled::Served(recorded) => {
                let outputs = recorded_outputs(&label, recorded)?;
                recording.served(outputs.clone());
                return replayed(&label, outputs);
            }
            Journaled::Record(journal_label) => recording.journal = Some((self.clone(), journal_label)),
            Journaled::Off => {}
        }
        Ok(live(label, file, audio, recording))
    }
}

/// The recorded segments, then the recorded error if the stream ended in
/// one. A stream the program stopped reading replays the segments it read.
pub(super) fn replayed(label: &str, recorded: Vec<serde_json::Value>) -> Result<TranscriptStream, RuntimeError> {
    let failed = |message: String| RuntimeError::LocalModelFailed { model: label.to_string(), message };
    let (segments, error) = recorded_transcript(label, recorded)?;
    let mut items: Vec<Result<TranscriptSegment, RuntimeError>> = segments.into_iter().map(Ok).collect();
    if let Some(message) = error {
        items.push(Err(failed(message)));
    }
    Ok(Box::pin(futures::stream::iter(items)))
}

/// A recorded transcript's segments, and the error it ended in if it
/// ended in one.
pub(super) fn recorded_transcript(label: &str, recorded: Vec<serde_json::Value>) -> Result<(Vec<TranscriptSegment>, Option<String>), RuntimeError> {
    let failed = |message: String| RuntimeError::LocalModelFailed { model: label.to_string(), message };
    let [result] = recorded.as_slice() else {
        return Err(failed(format!("the recorded transcript has {} results, not one", recorded.len())));
    };
    let segments = result
        .get("segments")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| failed("the recorded transcript has no segments".to_string()))?
        .iter()
        .map(|segment| TranscriptSegment::from_json(segment).ok_or_else(|| failed("a recorded segment is not a segment".to_string())))
        .collect::<Result<Vec<_>, _>>()?;
    let error = (result.get("end").and_then(serde_json::Value::as_str) == Some("error"))
        .then(|| result.get("error").and_then(serde_json::Value::as_str).unwrap_or("the transcript failed").to_string());
    Ok((segments, error))
}

/// Decode and transcribe on a blocking thread, handing each segment over
/// as it is decoded. Dropping the stream stops the decoding at the next
/// segment.
fn live(label: String, file: Arc<WhisperModel>, audio: AudioInput, recording: Recording) -> TranscriptStream {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<Result<TranscriptSegment, String>>();
    tokio::task::spawn_blocking(move || {
        if let Err(message) = transcribe_on_this_thread(&file, &audio.bytes, &sender) {
            let _ = sender.send(Err(message));
        }
    });
    let stream = futures::stream::unfold((receiver, recording), move |(mut receiver, mut recording)| {
        let label = label.clone();
        async move {
            match receiver.recv().await {
                Some(Ok(segment)) => {
                    recording.segments.push(segment.to_json());
                    Some((Ok(segment), (receiver, recording)))
                }
                Some(Err(message)) => {
                    recording.finish("error", Some(message.clone()));
                    Some((Err(RuntimeError::LocalModelFailed { model: label, message }), (receiver, recording)))
                }
                None => match recording.complete() {
                    Ok(()) => None,
                    Err(error) => Some((Err(error), (receiver, recording))),
                },
            }
        }
    });
    // An error ends the transcript: nothing follows it.
    Box::pin(stream.scan(false, |ended, item| {
        let ended_now = item.is_err();
        let next = if *ended { None } else { Some(item) };
        *ended = ended_now;
        futures::future::ready(next)
    }))
}

#[cfg(feature = "local-models")]
fn transcribe_on_this_thread(
    file: &WhisperModel,
    bytes: &[u8],
    sender: &tokio::sync::mpsc::UnboundedSender<Result<TranscriptSegment, String>>,
) -> Result<(), String> {
    let samples = corvid_models::whisper::decode_audio(bytes).map_err(|error| error.to_string())?;
    file.transcribe_until(&samples, |segment| {
        let handed = TranscriptSegment { start_ms: segment.start_ms, end_ms: segment.end_ms, text: segment.text.clone() };
        if sender.send(Ok(handed)).is_err() {
            // The program stopped reading.
            std::ops::ControlFlow::Break(())
        } else {
            std::ops::ControlFlow::Continue(())
        }
    })
    .map(|_| ())
    .map_err(|error| error.to_string())
}

// A corvid without local models cannot open a speech model, so it never
// reaches this.
#[cfg(not(feature = "local-models"))]
fn transcribe_on_this_thread(
    _file: &WhisperModel,
    _bytes: &[u8],
    _sender: &tokio::sync::mpsc::UnboundedSender<Result<TranscriptSegment, String>>,
) -> Result<(), String> {
    Err("this corvid was built without local models; install a release, or build with `--features local-models`".to_string())
}

/// The record of a live transcript, written once when it ends, or when
/// the program drops it, as `cancelled`.
struct Recording {
    tracer: Tracer,
    /// In differential replay: the runtime, the step and the recorded
    /// result to compare the live one with when the stream ends.
    compare: Option<(Runtime, usize, Vec<serde_json::Value>)>,
    label: String,
    segments: Vec<serde_json::Value>,
    started: std::time::Instant,
    finished: bool,
    /// In a durable job: the runtime bound to it and the label to record
    /// the transcript under when it ends complete.
    journal: Option<(Runtime, String)>,
}

impl Recording {
    fn new(tracer: Tracer, label: String) -> Self {
        Self { tracer, compare: None, label, segments: Vec::new(), started: std::time::Instant::now(), finished: false, journal: None }
    }

    /// The transcript ended complete: record it in the job's journal,
    /// when it runs in a job, then in the trace. A journal that cannot be
    /// written is the transcript's failure.
    fn complete(&mut self) -> Result<(), RuntimeError> {
        let journaled = match self.journal.take() {
            Some((runtime, label)) if !self.finished => runtime.paid_record(&label, vec![serde_json::json!({ "segments": self.segments, "end": "complete" })]),
            _ => Ok(()),
        };
        self.finish("complete", None);
        journaled
    }

    /// The transcript was served from the job's journal: its recorded
    /// outputs are the trace's, and nothing more is recorded for it.
    fn served(&mut self, outputs: Vec<serde_json::Value>) {
        self.finished = true;
        self.emit(outputs);
    }

    fn finish(&mut self, end: &str, error: Option<String>) {
        if self.finished {
            return;
        }
        self.finished = true;
        let mut result = serde_json::json!({ "segments": std::mem::take(&mut self.segments), "end": end });
        if let Some(error) = error {
            result["error"] = serde_json::json!(error);
        }
        if let Some((runtime, step, recorded)) = self.compare.take() {
            if let Ok(Some(replay)) = runtime.replay_source() {
                replay.compare_model_outputs(step, &self.label, recorded, vec![result.clone()]);
            }
        }
        self.emit(vec![result]);
    }

    fn emit(&self, outputs: Vec<serde_json::Value>) {
        if !self.tracer.is_enabled() {
            return;
        }
        self.tracer.emit(TraceEvent::ModelResult {
            ts_ms: now_ms(),
            run_id: self.tracer.run_id().to_string(),
            model: self.label.clone(),
            outputs,
            latency_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            unusable: None,
        });
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.finish("cancelled", None);
    }
}
