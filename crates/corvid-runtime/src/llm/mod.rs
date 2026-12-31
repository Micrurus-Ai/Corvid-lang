//! LLM adapter surface.
//!
//! An adapter is a strategy for turning a `LlmRequest` (model, rendered
//! prompt, optional structured schema) into an `LlmResponse` (a JSON
//! value matching the prompt's declared return type). Adapters are
//! registered into the runtime's `LlmRegistry`, dispatched by model
//! prefix.
//!
//! The runtime always ships a `MockAdapter` for tests and offline demos.
//! Provider-backed adapters are layered on top of the same interface.

pub mod anthropic;
pub mod answer_source;
mod anthropic_batch;
mod anthropic_tools;
pub mod declared_model;
pub mod gemini;
pub mod local_model;
pub mod mock;
pub mod local_models_found;
pub mod ollama;
pub mod openai;
mod openai_batch;
pub mod openai_compat;
pub mod providers;
pub mod quarantine;
pub mod recorded;
mod sse;
pub mod stream_items;
mod item_relay;

pub use quarantine::QuarantinedLlmAdapter;

use crate::calibration::CalibrationObservation;
use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use futures::future::BoxFuture;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;

/// Sampling parameters (slice 46a): `temperature` / `top_p` /
/// `max_tokens`, resolved by the CALLER (prompt modifier overrides
/// beat model-declaration fields; `None` means the adapter's
/// default). Recorded in the trace so replays document the exact
/// request that produced the recorded response.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SamplingParams {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<u64>,
}

impl SamplingParams {
    pub fn is_default(&self) -> bool {
        self.temperature.is_none() && self.top_p.is_none() && self.max_tokens.is_none()
    }

    /// JSON shape recorded in `TraceEvent::LlmCall`.
    pub fn to_trace_json(&self) -> Option<serde_json::Value> {
        if self.is_default() {
            return None;
        }
        let mut m = serde_json::Map::new();
        if let Some(t) = self.temperature {
            m.insert("temperature".into(), t.into());
        }
        if let Some(p) = self.top_p {
            m.insert("top_p".into(), p.into());
        }
        if let Some(mt) = self.max_tokens {
            m.insert("max_tokens".into(), mt.into());
        }
        Some(serde_json::Value::Object(m))
    }
}

/// One role-tagged message of a multi-message prompt (slice 46b).
/// `role` is `"system"`, `"user"`, or `"assistant"` — validated at
/// parse time; adapters map roles to their native shapes.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmMessage {
    pub role: String,
    pub content: String,
    pub images: Vec<PromptImage>,
}

pub mod batch;
mod image;
mod object_root;
mod openai_strict;
mod written_order;
pub use image::PromptImage;

/// Request handed to an adapter.
#[derive(Debug, Clone)]
pub struct LlmRequest {
    /// Name of the prompt declaration (used for tracing + mock keying).
    pub prompt: String,
    /// Model name from runtime config (e.g. `claude-opus-4-6`). May be
    /// empty if the caller relied on the adapter's default.
    pub model: String,
    /// Rendered prompt body — template with parameters substituted in.
    pub rendered: String,
    /// Free-form arguments passed to the prompt, marshalled to JSON.
    /// Adapters that support structured input use these directly; others
    /// can rely on `rendered` alone.
    pub args: Vec<serde_json::Value>,
    /// JSON Schema describing the expected response shape. Adapters use
    /// this to ask the model for structured output (Anthropic via
    /// `tool_use`, OpenAI via `response_format: {type: "json_schema"}`).
    /// `None` means the caller doesn't care about structure — the adapter
    /// returns whatever the model produced.
    pub output_schema: Option<serde_json::Value>,
    /// The name of the type the reply is asked for, as the program declares
    /// it (`corvid_prompt_format::prompt_reply_type_name`), or `None` for a
    /// reply in plain text or a call made outside a prompt. Recorded next to
    /// the schema so replay's divergence can name a changed record type. It
    /// is part of no identity: no replay match, journal label, cache key or
    /// fingerprint reads it, so a recording made before it was recorded
    /// replays as before.
    pub output_type: Option<String>,
    /// Sampling parameters (slice 46a). Defaults leave every knob
    /// at the adapter's own default.
    pub sampling: SamplingParams,
    /// Multi-message form (slice 46b). Empty means the prompt is
    /// the classic single-template form: adapters send `rendered`
    /// as one user message. Non-empty means adapters build their
    /// provider-native message array from these and `rendered` is
    /// the role-labeled concatenation (canonical for traces, cache
    /// fingerprints, token estimates, and mock keying).
    pub messages: Vec<LlmMessage>,
    /// Where the provider may cache the prompt (`with provider_cache`,
    /// AI breadth B6b); `None` asks for no caching.
    pub cache_point: Option<CachePoint>,
    /// The module that declares the prompt, `None` for the program's own
    /// file. A language model a module imports answers only that module's
    /// prompts, so two modules may each import one as `local_chat`. Never
    /// traced: a trace names the model by its alias alone.
    pub declared_in: Option<std::path::PathBuf>,
}

/// The end of a prompt's fixed text, which a provider whose prompt cache
/// is opt-in (Anthropic) is asked to cache: everything before it is the
/// same on every call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CachePoint {
    /// After the system messages.
    AfterSystem,
    /// After the first `bytes` of the single user message: the template's
    /// text before its first placeholder.
    AfterPrefix { bytes: usize },
}

/// Native function definitions and the completed exchanges in a tool conversation.
#[derive(Debug, Default)]
pub struct ToolTurn {
    pub definitions: Vec<serde_json::Value>,
    pub history: Vec<serde_json::Value>,
    /// The next turn must produce the final answer within the remaining allowance.
    pub final_answer_only: bool,
}

/// Borrowed request shape for hot paths that already hold prompt/model/rendered
/// as borrowed strings and do not need to allocate an owned wrapper just to
/// cross the runtime boundary.
#[derive(Debug, Clone, Copy)]
pub struct LlmRequestRef<'a> {
    pub tool_turn: Option<&'a ToolTurn>,
    pub prompt: &'a str,
    pub model: &'a str,
    pub rendered: &'a str,
    pub args: &'a [serde_json::Value],
    pub output_schema: Option<&'a serde_json::Value>,
    /// The name of the type the reply is read as, as on [`LlmRequest`].
    pub output_type: Option<&'a str>,
    pub sampling: SamplingParams,
    pub messages: &'a [LlmMessage],
    pub cache_point: Option<CachePoint>,
    pub declared_in: Option<&'a std::path::Path>,
}

impl LlmRequest {
    pub fn as_ref(&self) -> LlmRequestRef<'_> {
        LlmRequestRef {
            tool_turn: None,
            prompt: &self.prompt,
            model: &self.model,
            rendered: &self.rendered,
            args: &self.args,
            output_schema: self.output_schema.as_ref(),
            output_type: self.output_type.as_deref(),
            sampling: self.sampling,
            messages: &self.messages,
            cache_point: self.cache_point,
            declared_in: self.declared_in.as_deref(),
        }
    }
}

impl<'a> LlmRequestRef<'a> {
    pub fn with_model(self, model: &'a str) -> Self {
        Self { model, ..self }
    }

    pub fn prompt_cow(&self) -> Cow<'a, str> {
        Cow::Borrowed(self.prompt)
    }

    pub fn model_cow(&self) -> Cow<'a, str> {
        Cow::Borrowed(self.model)
    }

    pub fn rendered_cow(&self) -> Cow<'a, str> {
        Cow::Borrowed(self.rendered)
    }
}

/// Response returned by an adapter. The `value` is the JSON shape that
/// the interpreter will marshal back into the prompt's declared return
/// type. For string-returning prompts this is a JSON string; for struct
/// returns it's a JSON object whose keys match the declared fields.
///
/// `usage` records the token counts the provider reports. The runtime
/// aggregates these per process and can feed higher-level budgeting
/// features later. Adapters that
/// don't have token info from the provider report zeros.
#[derive(Debug, Clone)]
pub struct LlmResponse {
    pub value: serde_json::Value,
    pub usage: TokenUsage,
    pub confidence: Option<f64>,
    pub calibration: Option<CalibrationObservation>,
    /// Chunk boundaries of a streamed response (slice 46d) — byte
    /// offsets into the textual value where provider chunks ended.
    /// `None` for non-streamed calls. Replay substitution carries
    /// the recorded boundaries back so the VM re-chunks
    /// identically.
    pub chunk_boundaries: Option<Vec<u64>>,
    /// For a local model, the engine and device that generated the
    /// answer, which the trace records.
    pub engine: Option<String>,
    pub device: Option<String>,
    /// For an answer read from a project's recorded answers, the file and
    /// the line it was read from; `None` for every other answer. It
    /// travels with the answer, so whoever refuses the answer can say
    /// which line to correct without looking the question up again.
    pub recorded_from: Option<recorded::RecordedSource>,
    /// The model that answered, when it is not the one the call was sent
    /// to: the call failed there and moved (`fall_back_to`). Whoever charges
    /// the answer charges it at this model's price
    /// ([`Self::charged_model`]).
    pub answered_by: Option<String>,
    /// Whether the answer is one the prompt's cache kept (`cacheable`).
    /// No model was asked, so it costs nothing: whoever charges an answer
    /// asks this first. No count of tokens says it, since a provider that
    /// reports none is charged a bound.
    pub from_cache: bool,
}

impl LlmResponse {
    /// An answer and what it cost, with nothing else known about it. Every
    /// other way to make a response starts here, so a new field is given
    /// its empty value in this one place.
    pub fn new(value: serde_json::Value, usage: TokenUsage) -> Self {
        Self {
            value,
            usage,
            confidence: None,
            calibration: None,
            chunk_boundaries: None,
            engine: None,
            device: None,
            recorded_from: None,
            answered_by: None,
            from_cache: false,
        }
    }

    /// The model this answer is charged at, for a call sent to `sent_to`.
    pub fn charged_model<'a>(&'a self, sent_to: &'a str) -> &'a str {
        self.answered_by.as_deref().unwrap_or(sent_to)
    }

    pub fn with_confidence(
        value: serde_json::Value,
        usage: TokenUsage,
        confidence: f64,
    ) -> Self {
        Self { confidence: Some(confidence.clamp(0.0, 1.0)), ..Self::new(value, usage) }
    }

    pub fn with_calibration(
        value: serde_json::Value,
        usage: TokenUsage,
        actual_correct: bool,
    ) -> Self {
        Self { calibration: Some(CalibrationObservation { actual_correct }), ..Self::new(value, usage) }
    }

    /// An answer read from a project's recorded answers, at `source`. It
    /// cost nothing.
    pub fn recorded(value: serde_json::Value, source: recorded::RecordedSource) -> Self {
        Self { recorded_from: Some(source), ..Self::new(value, TokenUsage::default()) }
    }
}

/// Token counts for a single LLM call. Filled in by adapters from the
/// provider's response (every major API returns these). Zeros mean
/// "the provider didn't report" (e.g., older endpoints, mocks).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    /// Prompt tokens the provider read from its prompt cache.
    #[serde(default)]
    pub cache_read_tokens: u32,
    /// Prompt tokens the provider wrote to its prompt cache.
    #[serde(default)]
    pub cache_write_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderHealth {
    pub adapter: String,
    pub consecutive_failures: u64,
    pub last_success_ms: Option<u64>,
    pub last_failure_ms: Option<u64>,
    pub degraded: bool,
}

impl ProviderHealth {
    fn new(adapter: impl Into<String>) -> Self {
        Self {
            adapter: adapter.into(),
            consecutive_failures: 0,
            last_success_ms: None,
            last_failure_ms: None,
            degraded: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmCallOutcome {
    pub adapter: String,
    pub response: LlmResponse,
}

/// No registered adapter serves `model`. When a known provider serves it
/// and only its key is missing, the error names the key to set.
fn no_adapter_error(model: &str) -> RuntimeError {
    providers::missing_adapter_error(model, &|var| std::env::var(var).ok())
}

/// Trait every LLM adapter implements.
pub trait LlmAdapter: Send + Sync {
    fn supports_tool_turns(&self) -> bool { false }
    /// Adapter identifier used for diagnostics and tracing.
    fn name(&self) -> &str;

    /// Whether this adapter handles `model`. The registry uses this to
    /// dispatch — first match wins, in registration order.
    fn handles(&self, model: &str) -> bool;

    /// Whether this adapter answers before a program's local models: the
    /// test stand-in and recorded answers do, since a run that chose them
    /// asks no model (B21). Providers do not.
    fn precedes_local_models(&self) -> bool { false }

    /// For a language model a module imports: that module, `None` for the
    /// program's own file. It answers only that module's prompts. `None`
    /// here (the default) is an adapter every module's prompts reach.
    fn imported_by(&self) -> Option<Option<&std::path::Path>> { None }

    /// The name of the provider adapter a call reaches through this one:
    /// its own, unless it forwards to a provider, as a declared model does.
    /// The runtime reads the provider's billing from it (model prices MP-2).
    fn serving_adapter_name(&self) -> &str { self.name() }

    /// The provider's batch API (batch requests BR-3), or `None` when it has
    /// none, so a `with batch` call is refused rather than sent ordinarily.
    fn batch(&self) -> Option<&dyn batch::BatchApi> { None }

    /// This adapter again, its HTTPS client made to trust the certificate
    /// authorities `[http] trust` names besides the built-in roots, or
    /// `None` for one that makes no HTTPS call of its own (a stand-in, a
    /// local model). `RuntimeBuilder::build` calls it on every registered
    /// adapter, so the declaration reaches every provider however the
    /// runtime was put together.
    fn trusting(&self, _trust: &crate::http_trust::HttpTrust) -> Option<Arc<dyn LlmAdapter>> { None }

    /// Perform the call. Implementations may take however long they need;
    /// the interpreter awaits.
    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>>;

    /// Stream the response incrementally (slice 46d). The default
    /// implementation performs a whole `call` and yields it as one
    /// final chunk, so adapters without native streaming (and the
    /// mock) keep working through the streaming path.
    fn stream<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmChunkStream, RuntimeError>> {
        Box::pin(async move {
            let resp = self.call(req).await?;
            let text = match resp.value {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            };
            let usage = resp.usage;
            let confidence = resp.confidence;
            let stream = futures::stream::once(async move {
                Ok(LlmStreamChunk {
                    delta: text,
                    done: true,
                    usage: Some(usage),
                    confidence,
                })
            });
            Ok(Box::pin(stream) as LlmChunkStream)
        })
    }
}

/// One incremental delta of a streamed response (slice 46d).
/// `usage`/`confidence` ride the FINAL chunk when the provider (or
/// the whole-call fallback) reports them; mid-stream deltas carry
/// `None` and consumers fall back to estimates.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmStreamChunk {
    pub delta: String,
    pub done: bool,
    pub usage: Option<TokenUsage>,
    pub confidence: Option<f64>,
}

/// A stream of deltas from an adapter.
pub type LlmChunkStream =
    futures::stream::BoxStream<'static, Result<LlmStreamChunk, RuntimeError>>;

/// Registry of LLM adapters. Cheap to clone.
#[derive(Clone, Default)]
pub struct LlmRegistry {
    adapters: Vec<Arc<dyn LlmAdapter>>,
    /// The program's own local models, by the name it imports each as
    /// (B51 N3). Registered when the program starts, after the runtime is
    /// built, so shared by every clone of the registry.
    local: Arc<std::sync::RwLock<Vec<Arc<dyn LlmAdapter>>>>,
    /// Whether a substitute replay quarantined every adapter, so a local
    /// model registered later is quarantined too.
    quarantined: bool,
    health: Arc<Mutex<BTreeMap<String, ProviderHealth>>>,
}

impl LlmRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, adapter: Arc<dyn LlmAdapter>) {
        self.adapters.push(adapter);
    }

    /// Replace every registered adapter with a `QuarantinedLlmAdapter`
    /// wrap of itself. Dispatch order, model-prefix matching, and
    /// health tracking are unchanged; only the `call` path now refuses
    /// live provider invocations with `RuntimeError::QuarantineViolation`.
    /// Called by `RuntimeBuilder::build` when entering a Substitute-mode
    /// replay (slice `35V2-P38-C-4`). Idempotent in behavior — wrapping
    /// an already-quarantined adapter still refuses live calls; the
    /// surface only ever calls this once during build, so re-wrapping
    /// is not a concern in practice.
    pub fn quarantine_all(&mut self) {
        let wrapped: Vec<Arc<dyn LlmAdapter>> = self
            .adapters
            .iter()
            .cloned()
            .map(|inner| {
                let wrap: Arc<dyn LlmAdapter> = Arc::new(QuarantinedLlmAdapter::wrap(inner));
                wrap
            })
            .collect();
        self.adapters = wrapped;
        self.quarantined = true;
        let mut local = self.local.write().unwrap();
        let wrapped: Vec<Arc<dyn LlmAdapter>> = local
            .iter()
            .cloned()
            .map(|inner| {
                let wrap: Arc<dyn LlmAdapter> = Arc::new(QuarantinedLlmAdapter::wrap(inner));
                wrap
            })
            .collect();
        *local = wrapped;
    }

    /// Make every registered adapter that calls a provider over HTTPS
    /// trust the authorities `trust` names, besides the built-in roots.
    /// Called by `RuntimeBuilder::build` before any call is made.
    pub fn trust_all(&mut self, trust: &crate::http_trust::HttpTrust) {
        let trusting = |adapter: &Arc<dyn LlmAdapter>| adapter.trusting(trust).unwrap_or_else(|| Arc::clone(adapter));
        self.adapters = self.adapters.iter().map(trusting).collect();
        let mut local = self.local.write().unwrap();
        *local = local.iter().map(trusting).collect();
    }

    /// Add a local model the program imports, replacing one of the same
    /// name. It answers after the test stand-in and recorded answers and
    /// before every provider.
    /// The registered adapter named `name`, such as a provider's.
    pub fn adapter_named(&self, name: &str) -> Option<Arc<dyn LlmAdapter>> {
        self.adapters.iter().find(|adapter| adapter.name() == name).cloned()
    }

    pub fn register_local(&self, adapter: Arc<dyn LlmAdapter>) {
        let adapter: Arc<dyn LlmAdapter> =
            if self.quarantined { Arc::new(QuarantinedLlmAdapter::wrap(adapter)) } else { adapter };
        let mut local = self.local.write().unwrap();
        // Two modules may each import a model under one name; each is kept.
        local.retain(|existing| existing.name() != adapter.name() || existing.imported_by() != adapter.imported_by());
        local.push(adapter);
    }

    /// The adapter that answers `model`: the first registered one that
    /// answers before local models, then a local model, then the rest in
    /// registration order.
    /// A language model a module imports answers only the prompts that
    /// module declares (`declared_in`); a lookup without a prompt, such as
    /// a price, finds the first local model of that name, and every local
    /// model of one name has the same provider and adapter name.
    fn adapter_for(&self, model: &str, declared_in: Option<Option<&std::path::Path>>) -> Option<Arc<dyn LlmAdapter>> {
        if let Some(adapter) = self.adapters.iter().find(|a| a.precedes_local_models() && a.handles(model)) {
            return Some(adapter.clone());
        }
        let serves = |a: &Arc<dyn LlmAdapter>| match (a.imported_by(), declared_in) {
            (Some(importer), Some(prompt_module)) => importer == prompt_module,
            _ => true,
        };
        if let Some(adapter) = self.local.read().unwrap().iter().find(|a| a.handles(model) && serves(a)) {
            return Some(adapter.clone());
        }
        self.adapters.iter().find(|a| !a.precedes_local_models() && a.handles(model)).cloned()
    }

    /// The adapter that answers `model`, for its batch API (batch requests
    /// BR-3).
    pub fn adapter_for_model(&self, req: &LlmRequestRef<'_>) -> Result<Arc<dyn LlmAdapter>, RuntimeError> {
        if req.model.is_empty() {
            return Err(RuntimeError::NoModelConfigured);
        }
        self.adapter_for(req.model, Some(req.declared_in)).ok_or_else(|| no_adapter_error(req.model))
    }

    /// Dispatch `req` to the first adapter whose `handles` returns true.
    pub async fn call(&self, req: &LlmRequestRef<'_>) -> Result<LlmResponse, RuntimeError> {
        Ok(self.call_with_adapter_name(req).await?.response)
    }

    /// Stream dispatch (slice 46d): first handling adapter, no
    /// fallback chain — the caller falls back to the whole-call
    /// path on setup errors.
    pub async fn stream(
        &self,
        req: &LlmRequestRef<'_>,
    ) -> Result<LlmChunkStream, RuntimeError> {
        let model = if req.model.is_empty() {
            return Err(RuntimeError::NoModelConfigured);
        } else {
            req.model
        };
        let adapter = self.adapter_for(model, Some(req.declared_in)).ok_or_else(|| no_adapter_error(model))?;
        adapter.stream(req).await
    }

    pub async fn call_with_adapter_name(
        &self,
        req: &LlmRequestRef<'_>,
    ) -> Result<LlmCallOutcome, RuntimeError> {
        let model = if req.model.is_empty() {
            return Err(RuntimeError::NoModelConfigured);
        } else {
            req.model
        };
        let adapter = self.adapter_for(model, Some(req.declared_in)).ok_or_else(|| no_adapter_error(model))?;
        let adapter_name = adapter.name().to_string();
        if req.tool_turn.is_some() && !adapter.supports_tool_turns() {
            return Err(RuntimeError::AdapterFailed {
                adapter: adapter_name,
                message: "this adapter does not support native function calls".into(),
            });
        }
        match adapter.call(req).await {
            Ok(response) => {
                self.record_success(&adapter_name);
                Ok(LlmCallOutcome {
                    adapter: adapter_name,
                    response,
                })
            }
            Err(err) => {
                self.record_failure(&adapter_name);
                Err(err)
            }
        }
    }

    /// Names of all registered adapters, in registration order.
    pub fn names(&self) -> Vec<String> {
        let local = self.local.read().unwrap();
        self.adapters.iter().chain(local.iter()).map(|a| a.name().to_string()).collect()
    }

    /// The provider a call to `model` reaches, when Corvid calls one
    /// directly; `None` for a mock, a local model, or no adapter at all.
    pub fn serving_provider(&self, model: &str) -> Option<&'static providers::ModelProvider> {
        self.adapter_for(model, None).and_then(|adapter| providers::provider_with_adapter(adapter.serving_adapter_name()))
    }

    pub fn adapter_name_for_model(&self, model: &str) -> Option<String> {
        self.adapter_for(model, None).map(|adapter| adapter.name().to_string())
    }

    pub fn health(&self) -> Vec<ProviderHealth> {
        let health = self.health.lock().unwrap();
        self.adapters
            .iter()
            .map(|adapter| {
                health
                    .get(adapter.name())
                    .cloned()
                    .unwrap_or_else(|| ProviderHealth::new(adapter.name()))
            })
            .collect()
    }

    fn record_success(&self, adapter: &str) {
        let mut health = self.health.lock().unwrap();
        let entry = health
            .entry(adapter.to_string())
            .or_insert_with(|| ProviderHealth::new(adapter));
        entry.consecutive_failures = 0;
        entry.last_success_ms = Some(now_ms());
        entry.degraded = false;
    }

    fn record_failure(&self, adapter: &str) {
        let mut health = self.health.lock().unwrap();
        let entry = health
            .entry(adapter.to_string())
            .or_insert_with(|| ProviderHealth::new(adapter));
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        entry.last_failure_ms = Some(now_ms());
        entry.degraded = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::mock::MockAdapter;

    #[tokio::test]
    async fn mock_adapter_returns_canned_response() {
        let mut reg = LlmRegistry::new();
        reg.register(Arc::new(MockAdapter::new("mock-1").reply(
            "decide_refund",
            serde_json::json!({"should_refund": true}),
        )));
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "decide_refund".into(),
            model: "mock-1".into(),
            rendered: "Decide whether to refund.".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        };
        let resp = reg.call(&req.as_ref()).await.unwrap();
        assert_eq!(resp.value, serde_json::json!({"should_refund": true}));
    }

    #[tokio::test]
    async fn missing_adapter_errors() {
        let reg = LlmRegistry::new();
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "x".into(),
            model: "my-own-model".into(),
            rendered: "".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        };
        let err = reg.call(&req.as_ref()).await.unwrap_err();
        // A model no known provider serves; a known provider without its
        // key is `ModelKeyMissing` (see `providers`).
        assert!(matches!(err, RuntimeError::NoAdapter(ref m) if m == "my-own-model"));
    }

    /// An adapter that answers every model with its own name, and says
    /// whether it answers before local models.
    struct Named(&'static str, bool, Option<&'static str>);

    impl LlmAdapter for Named {
        fn name(&self) -> &str {
            self.0
        }
        fn handles(&self, model: &str) -> bool {
            self.2.is_none_or(|only| only == model)
        }
        fn precedes_local_models(&self) -> bool {
            self.1
        }
        fn call<'a>(&'a self, _req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
            Box::pin(async move { Ok(LlmResponse::new(serde_json::json!(self.0), TokenUsage::default())) })
        }
    }

    /// B51 N3: a program's local model answers after the test stand-in and
    /// recorded answers, and before a provider, even one that answers every
    /// model; a local model registered again replaces the first.
    #[test]
    fn a_local_model_answers_after_stand_ins_and_before_providers() {
        let mut providers = LlmRegistry::new();
        providers.register(Arc::new(Named("any-provider", false, None)));
        providers.register_local(Arc::new(Named("local_chat", false, Some("local_chat"))));
        assert_eq!(providers.adapter_name_for_model("local_chat").as_deref(), Some("local_chat"));
        assert_eq!(providers.adapter_name_for_model("gpt-4o").as_deref(), Some("any-provider"));

        let mut stand_in = LlmRegistry::new();
        stand_in.register(Arc::new(Named("recorded-answers", true, None)));
        stand_in.register_local(Arc::new(Named("local_chat", false, Some("local_chat"))));
        assert_eq!(stand_in.adapter_name_for_model("local_chat").as_deref(), Some("recorded-answers"));

        let clone = providers.clone();
        providers.register_local(Arc::new(Named("local_chat", false, Some("local_chat"))));
        assert_eq!(clone.names().iter().filter(|name| *name == "local_chat").count(), 1, "replaced, and shared by clones");
    }

    #[tokio::test]
    async fn registry_records_adapter_health() {
        let mut reg = LlmRegistry::new();
        reg.register(Arc::new(
            MockAdapter::new("mock-1").reply("ok", serde_json::json!("yes")),
        ));
        let missing = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "missing".into(),
            model: "mock-1".into(),
            rendered: "".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        };
        let err = reg.call(&missing.as_ref()).await.unwrap_err();
        assert!(matches!(err, RuntimeError::AdapterFailed { .. }));
        let health = reg.health();
        assert_eq!(health[0].adapter, "mock-1");
        assert_eq!(health[0].consecutive_failures, 1);
        assert!(health[0].degraded);

        let ok = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "ok".into(),
            model: "mock-1".into(),
            rendered: "".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        };
        reg.call(&ok.as_ref()).await.unwrap();
        let health = reg.health();
        assert_eq!(health[0].consecutive_failures, 0);
        assert!(!health[0].degraded);
        assert!(health[0].last_success_ms.is_some());
    }

    #[test]
    fn registry_resolves_adapter_name_for_model_without_calling() {
        let mut reg = LlmRegistry::new();
        reg.register(Arc::new(MockAdapter::new("mock-1")));
        assert_eq!(
            reg.adapter_name_for_model("mock-1").as_deref(),
            Some("mock-1")
        );
        assert_eq!(reg.adapter_name_for_model("missing"), None);
    }

    #[tokio::test]
    async fn empty_model_errors() {
        let reg = LlmRegistry::new();
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "x".into(),
            model: String::new(),
            rendered: "".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        };
        let err = reg.call(&req.as_ref()).await.unwrap_err();
        assert!(matches!(err, RuntimeError::NoModelConfigured));
    }
}
