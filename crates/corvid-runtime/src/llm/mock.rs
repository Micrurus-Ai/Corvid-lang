//! Mock LLM adapter. Used by tests and offline demos.
//!
//! Configured with a model name and a map of prompt-name to canned
//! response. Calls for unknown prompts return an `AdapterFailed` error so
//! tests do not silently pass on missing setup.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use futures::future::BoxFuture;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

fn profile_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("CORVID_PROFILE_EVENTS").ok().as_deref() == Some("1"))
}

static BENCH_PROMPT_WAIT_NS: AtomicU64 = AtomicU64::new(0);
static BENCH_MOCK_DISPATCH_NS: AtomicU64 = AtomicU64::new(0);

pub fn bench_prompt_wait_ns() -> u64 {
    BENCH_PROMPT_WAIT_NS.load(Ordering::Relaxed)
}

pub fn bench_mock_dispatch_ns() -> u64 {
    BENCH_MOCK_DISPATCH_NS.load(Ordering::Relaxed)
}

fn emit_wait_profile(kind: &str, name: &str, nominal_ms: u64, actual_ms: f64) {
    if !profile_enabled() {
        return;
    }
    let event = serde_json::json!({
        "kind": "wait",
        "source_kind": kind,
        "name": name,
        "nominal_ms": nominal_ms,
        "actual_ms": actual_ms,
    });
    eprintln!("CORVID_PROFILE_JSON={event}");
}

pub struct MockAdapter {
    name: String,
    /// Prompt name to canned response. Behind a Mutex so `reply` can be called
    /// after the adapter has been wrapped in `Arc`.
    replies: Mutex<HashMap<String, LlmResponse>>,
}

impl MockAdapter {
    pub fn new(model_name: impl Into<String>) -> Self {
        Self {
            name: model_name.into(),
            replies: Mutex::new(HashMap::new()),
        }
    }

    /// Builder-style: register a canned response for `prompt`.
    pub fn reply(self, prompt: impl Into<String>, value: serde_json::Value) -> Self {
        self.reply_with_usage(prompt, value, TokenUsage::default())
    }

    pub fn reply_with_usage(
        self,
        prompt: impl Into<String>,
        value: serde_json::Value,
        usage: TokenUsage,
    ) -> Self {
        self.replies
            .lock()
            .unwrap()
            .insert(prompt.into(), LlmResponse::new(value, usage));
        self
    }

    pub fn reply_with_confidence(
        self,
        prompt: impl Into<String>,
        value: serde_json::Value,
        usage: TokenUsage,
        confidence: f64,
    ) -> Self {
        self.replies.lock().unwrap().insert(
            prompt.into(),
            LlmResponse::with_confidence(value, usage, confidence),
        );
        self
    }

    pub fn reply_with_calibration(
        self,
        prompt: impl Into<String>,
        value: serde_json::Value,
        usage: TokenUsage,
        actual_correct: bool,
    ) -> Self {
        self.replies.lock().unwrap().insert(
            prompt.into(),
            LlmResponse::with_calibration(value, usage, actual_correct),
        );
        self
    }

    /// Mutating variant for use after the adapter is shared.
    pub fn add_reply(&self, prompt: impl Into<String>, value: serde_json::Value) {
        self.add_reply_with_usage(prompt, value, TokenUsage::default());
    }

    pub fn add_reply_with_usage(
        &self,
        prompt: impl Into<String>,
        value: serde_json::Value,
        usage: TokenUsage,
    ) {
        self.replies
            .lock()
            .unwrap()
            .insert(prompt.into(), LlmResponse::new(value, usage));
    }

    pub fn add_reply_with_confidence(
        &self,
        prompt: impl Into<String>,
        value: serde_json::Value,
        usage: TokenUsage,
        confidence: f64,
    ) {
        self.replies.lock().unwrap().insert(
            prompt.into(),
            LlmResponse::with_confidence(value, usage, confidence),
        );
    }

    pub fn add_reply_with_calibration(
        &self,
        prompt: impl Into<String>,
        value: serde_json::Value,
        usage: TokenUsage,
        actual_correct: bool,
    ) {
        self.replies.lock().unwrap().insert(
            prompt.into(),
            LlmResponse::with_calibration(value, usage, actual_correct),
        );
    }
}

impl LlmAdapter for MockAdapter {
    fn supports_tool_turns(&self) -> bool { true }

    fn name(&self) -> &str {
        &self.name
    }

    fn handles(&self, model: &str) -> bool {
        model == self.name
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let response = self
                .replies
                .lock()
                .unwrap()
                .get(req.prompt)
                .cloned()
                .ok_or_else(|| RuntimeError::AdapterFailed {
                    adapter: self.name.clone(),
                    message: format!(
                        "no canned reply registered for prompt `{}`",
                        req.prompt
                    ),
                })?;
            Ok(response)
        })
    }
}

/// Test-mode mock configured entirely from env vars.
///
/// Legacy mode:
/// - `CORVID_TEST_MOCK_LLM_RESPONSE`: one fallback response for every prompt
///
/// Native benchmark mode:
/// - `CORVID_TEST_MOCK_LLM_REPLIES`: JSON object mapping prompt name to a
///   JSON value or an array of JSON values consumed in FIFO order
/// - `CORVID_TEST_MOCK_LLM_LATENCY_MS`: JSON object mapping prompt name to
///   a sleep duration in milliseconds
/// - `CORVID_TEST_MOCK_LLM_TOKENS`: `in,out`, the prompt and completion
///   tokens every answer reports, so a priced test model has a cost
pub struct EnvVarMockAdapter {
    name: String,
    fallback: serde_json::Value,
    replies: Mutex<HashMap<String, VecDeque<serde_json::Value>>>,
    latencies_ms: Mutex<HashMap<String, VecDeque<u64>>>,
    usage: TokenUsage,
    /// The batches checked in this process (batch requests BR-3): each is
    /// running, 0 of 1, on its first check, and answered after. With
    /// `CORVID_TEST_MOCK_LLM_BATCH_STATE`, the checks are kept in that
    /// directory instead, across processes.
    batches_checked: Mutex<std::collections::HashSet<String>>,
    /// `CORVID_TEST_MOCK_LLM_FAILS`: a JSON list of models whose calls fail
    /// as a provider's do in an outage, so a test can have a call move to
    /// the model its `corvid.toml` names (`fall_back_to`). The request is
    /// still written to the requests file.
    fails: std::collections::HashSet<String>,
    /// `CORVID_TEST_MOCK_LLM_CONFIDENCE`: a JSON object mapping a prompt's
    /// name, or `prompt@model` for one model's answers, to the confidence
    /// every answer to it reports, so a test can
    /// drive a clause that reads one (`progressive`).
    confidences: HashMap<String, f64>,
    /// `CORVID_TEST_MOCK_LLM_CALIBRATION`: a JSON object mapping
    /// `prompt@model` to whether that model's answers to the prompt are
    /// reported correct, so a test can drive `calibrated`.
    calibrations: HashMap<String, bool>,
    /// `CORVID_TEST_MOCK_LLM_REQUESTS`: a file each request is written to,
    /// one JSON line each, so a test can see what a built binary sent.
    requests_log: Option<std::path::PathBuf>,
    /// `CORVID_TEST_MOCK_LLM_STREAM_CHARS`: a streamed answer arrives in
    /// pieces of this many characters, the last one carrying its usage
    /// and confidence, so a test can see a stream of several chunks.
    /// Unset, a streamed answer is one chunk.
    stream_chars: Option<usize>,
    /// `CORVID_TEST_MOCK_LLM_STREAM_FAILS_AFTER`: a JSON object mapping a
    /// prompt's name to how many chunks of its streamed answer arrive
    /// before the stream fails, so a test can cut a stream midway.
    stream_fails_after: HashMap<String, usize>,
    /// `CORVID_TEST_MOCK_LLM_STREAM_CONFIDENCE`: a JSON object mapping a
    /// prompt's name to the confidence each chunk of its streamed answer
    /// reports, in order; a chunk past the list reports none.
    stream_confidences: HashMap<String, Vec<f64>>,
}

impl EnvVarMockAdapter {
    /// Write `req` to the requests file, when a test asked for one: the
    /// prompt, the model, the text, where the provider was asked to cache
    /// it, and, only when the request carries one, the most tokens its
    /// answer may take (`max_tokens`).
    fn log_request(&self, req: &LlmRequestRef<'_>) {
        use std::io::Write;
        let Some(path) = &self.requests_log else { return };
        let cache_point = match req.cache_point {
            None => serde_json::Value::Null,
            Some(crate::llm::CachePoint::AfterSystem) => serde_json::json!("after_system"),
            Some(crate::llm::CachePoint::AfterPrefix { bytes }) => serde_json::json!({ "after_prefix": bytes }),
        };
        let mut line = serde_json::json!({
            "prompt": req.prompt,
            "model": req.model,
            "rendered": req.rendered,
            "messages": req.messages.iter().map(logged_message).collect::<Vec<_>>(),
            "cache_point": cache_point,
        });
        if let Some(limit) = req.sampling.max_tokens {
            line["max_tokens"] = serde_json::json!(limit);
        }
        // One write per request: the members of an ensemble are asked at
        // once, and a line written in pieces would interleave with theirs.
        let mut whole = line.to_string();
        whole.push('\n');
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(whole.as_bytes());
        }
    }

    pub fn from_env() -> Self {
        let raw = std::env::var("CORVID_TEST_MOCK_LLM_RESPONSE").unwrap_or_default();
        let replies = std::env::var("CORVID_TEST_MOCK_LLM_REPLIES")
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&raw).ok())
            .map(|map| {
                map.into_iter()
                    .map(|(prompt, value)| {
                        let queue = match value {
                            serde_json::Value::Array(values) => values.into_iter().collect(),
                            other => VecDeque::from([other]),
                        };
                        (prompt, queue)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let latencies_ms = std::env::var("CORVID_TEST_MOCK_LLM_LATENCY_MS")
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&raw).ok())
            .map(|map| {
                map.into_iter()
                    .map(|(prompt, value)| {
                        let queue = match value {
                            serde_json::Value::Array(values) => values
                                .into_iter()
                                .filter_map(|v| v.as_u64())
                                .collect(),
                            other => other
                                .as_u64()
                                .map(|v| VecDeque::from([v]))
                                .unwrap_or_default(),
                        };
                        (prompt, queue)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let usage = std::env::var("CORVID_TEST_MOCK_LLM_TOKENS")
            .ok()
            .and_then(|raw| {
                let (input, output) = raw.split_once(',')?;
                let (input, output) = (input.trim().parse::<u32>().ok()?, output.trim().parse::<u32>().ok()?);
                Some(TokenUsage { prompt_tokens: input, completion_tokens: output, total_tokens: input + output, ..TokenUsage::default() })
            })
            .unwrap_or_default();
        Self {
            name: "env-mock-llm".into(),
            fallback: serde_json::Value::String(raw),
            replies: Mutex::new(replies),
            latencies_ms: Mutex::new(latencies_ms),
            usage,
            batches_checked: Mutex::default(),
            fails: std::env::var("CORVID_TEST_MOCK_LLM_FAILS")
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default(),
            confidences: std::env::var("CORVID_TEST_MOCK_LLM_CONFIDENCE")
                .ok()
                .and_then(|raw| serde_json::from_str::<HashMap<String, f64>>(&raw).ok())
                .unwrap_or_default(),
            calibrations: std::env::var("CORVID_TEST_MOCK_LLM_CALIBRATION")
                .ok()
                .and_then(|raw| serde_json::from_str::<HashMap<String, bool>>(&raw).ok())
                .unwrap_or_default(),
            requests_log: std::env::var_os("CORVID_TEST_MOCK_LLM_REQUESTS").map(std::path::PathBuf::from),
            stream_chars: std::env::var("CORVID_TEST_MOCK_LLM_STREAM_CHARS").ok().and_then(|raw| raw.trim().parse().ok()).filter(|chars| *chars > 0),
            stream_confidences: std::env::var("CORVID_TEST_MOCK_LLM_STREAM_CONFIDENCE")
                .ok()
                .and_then(|raw| serde_json::from_str::<HashMap<String, Vec<f64>>>(&raw).ok())
                .unwrap_or_default(),
            stream_fails_after: std::env::var("CORVID_TEST_MOCK_LLM_STREAM_FAILS_AFTER")
                .ok()
                .and_then(|raw| serde_json::from_str::<HashMap<String, usize>>(&raw).ok())
                .unwrap_or_default(),
        }
    }
}

/// A message as the request log writes it: its role and text, and the
/// images it carries when it carries any, so a test can see that both
/// engines send a prompt's picture the same way.
fn logged_message(message: &crate::llm::LlmMessage) -> serde_json::Value {
    let mut logged = serde_json::json!({ "role": message.role, "content": message.content });
    if !message.images.is_empty() {
        logged["images"] = message.images.iter().map(|image| serde_json::json!({ "media_type": image.media_type, "data_base64": image.data_base64 })).collect();
    }
    logged
}

impl LlmAdapter for EnvVarMockAdapter {
    /// A run that chose it asks no model, so it answers before local models.
    fn precedes_local_models(&self) -> bool {
        true
    }

    fn supports_tool_turns(&self) -> bool { true }

    fn name(&self) -> &str {
        &self.name
    }

    fn batch(&self) -> Option<&dyn crate::llm::batch::BatchApi> {
        Some(self)
    }

    fn handles(&self, _model: &str) -> bool {
        // Wildcard match — once registered, this adapter handles
        // every model spec. The bridge only registers it when
        // CORVID_TEST_MOCK_LLM=1, and the registry's first-match
        // dispatch means the env mock takes precedence over real
        // providers in test mode.
        true
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        let prompt = req.prompt;
        self.log_request(req);
        if self.fails.contains(req.model) {
            let failed = RuntimeError::AdapterFailed { adapter: self.name.clone(), message: format!("model `{}` is not answering", req.model) };
            return Box::pin(async move { Err(failed) });
        }
        // A confidence named `prompt@model` is that model's, so a test can
        // have a stronger model answer more surely than the first.
        let confidence = self.confidences.get(&format!("{prompt}@{}", req.model)).or_else(|| self.confidences.get(prompt)).copied();
        // A reply or a correctness named `prompt@model` is that model's:
        // an `ensemble` asks its members at once, so they cannot share
        // one queue in order.
        let for_model = format!("{prompt}@{}", req.model);
        let calibration = self.calibrations.get(&for_model).copied();
        let usage = self.usage.clone();
        let value = {
            let mut replies = self.replies.lock().unwrap();
            let key = if replies.contains_key(&for_model) { for_model.as_str() } else { prompt };
            replies
                .get_mut(key)
                .and_then(|queue| if queue.len() > 1 || key == prompt { queue.pop_front() } else { queue.front().cloned() })
                .unwrap_or_else(|| self.fallback.clone())
        };
        let latency_ms = {
            let latency_lookup_start = Instant::now();
            let mut latencies = self.latencies_ms.lock().unwrap();
            let value = latencies
                .get_mut(prompt)
                .and_then(|queue| queue.pop_front())
                .unwrap_or(0);
            BENCH_MOCK_DISPATCH_NS.fetch_add(
                latency_lookup_start.elapsed().as_nanos() as u64,
                Ordering::Relaxed,
            );
            value
        };

        Box::pin(async move {
            if latency_ms > 0 {
                let start = Instant::now();
                tokio::time::sleep(std::time::Duration::from_millis(latency_ms)).await;
                let actual_ms = start.elapsed().as_secs_f64() * 1000.0;
                BENCH_PROMPT_WAIT_NS.fetch_add((actual_ms * 1_000_000.0) as u64, Ordering::Relaxed);
                emit_wait_profile(
                    "prompt",
                    &prompt,
                    latency_ms,
                    actual_ms,
                );
            }
            let response_wrap_start = Instant::now();
            BENCH_MOCK_DISPATCH_NS.fetch_add(
                response_wrap_start.elapsed().as_nanos() as u64,
                Ordering::Relaxed,
            );
            let mut response = match confidence {
                Some(confidence) => LlmResponse::with_confidence(value, usage, confidence),
                None => LlmResponse::new(value, usage),
            };
            if let Some(actual_correct) = calibration {
                response.calibration = Some(crate::calibration::CalibrationObservation { actual_correct });
            }
            Ok(response)
        })
    }

    fn stream<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<crate::llm::LlmChunkStream, RuntimeError>> {
        Box::pin(async move {
            let response = self.call(req).await?;
            let text = match response.value {
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            };
            let characters: Vec<char> = text.chars().collect();
            let mut pieces: Vec<String> = match self.stream_chars {
                Some(size) => characters.chunks(size).map(|piece| piece.iter().collect()).collect(),
                None => vec![text],
            };
            if pieces.is_empty() {
                pieces.push(String::new());
            }
            let last = pieces.len() - 1;
            let mut chunks: Vec<Result<crate::llm::LlmStreamChunk, RuntimeError>> = pieces
                .into_iter()
                .enumerate()
                .map(|(index, delta)| {
                    let done = index == last;
                    Ok(crate::llm::LlmStreamChunk {
                        delta,
                        done,
                        usage: done.then(|| response.usage.clone()),
                        confidence: match self.stream_confidences.get(req.prompt) {
                            Some(each) => each.get(index).copied(),
                            None if done => response.confidence,
                            None => None,
                        },
                    })
                })
                .collect();
            if let Some(delivered) = self.stream_fails_after.get(req.prompt) {
                chunks.truncate(*delivered);
                chunks.push(Err(RuntimeError::AdapterFailed { adapter: self.name.clone(), message: "the stream was cut".into() }));
            }
            Ok(Box::pin(futures::stream::iter(chunks)) as crate::llm::LlmChunkStream)
        })
    }
}

/// A batch API for the test stand-in, so a `with batch` prompt runs whole
/// through a served app's durable jobs without a provider: a batch is named
/// for its custom id, is running (0 of 1) on its first check in a process,
/// and answers what an ordinary call would after.
impl crate::llm::batch::BatchApi for EnvVarMockAdapter {
    fn submit<'a>(&'a self, _req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        Box::pin(async move { Ok(format!("mockbatch-{custom_id}")) })
    }

    fn find<'a>(&'a self, _custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async { Ok(None) })
    }

    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, batch_id: &'a str, _custom_id: &'a str) -> BoxFuture<'a, Result<crate::llm::batch::BatchState, RuntimeError>> {
        Box::pin(async move {
            // `CORVID_TEST_MOCK_LLM_BATCH_STATE` names a directory that keeps
            // the batches checked across processes, so a batch a job's first
            // run checked is answered in its next, as a compiled job runner
            // runs each job in a process of its own (native durable jobs).
            let first_check = match std::env::var_os("CORVID_TEST_MOCK_LLM_BATCH_STATE") {
                Some(dir) => {
                    let mark = std::path::Path::new(&dir).join(batch_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_"));
                    let first = !mark.exists();
                    if first {
                        std::fs::write(&mark, b"checked").map_err(|error| RuntimeError::Other(format!("the test batch state cannot be kept: {error}")))?;
                    }
                    first
                }
                None => self.batches_checked.lock().unwrap().insert(batch_id.to_string()),
            };
            if first_check {
                return Ok(crate::llm::batch::BatchState::Running { finished: Some(0), total: Some(1) });
            }
            Ok(crate::llm::batch::BatchState::Answered(self.call(req).await?))
        })
    }
}
