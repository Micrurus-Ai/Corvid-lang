//! `Runtime` — the top-level glue the interpreter calls into.
//!
//! Bundles the tool registry, LLM registry, approver, and tracer behind
//! one handle. Construct with `Runtime::builder()`, populate with tools
//! and adapters, freeze with `.build()`. Pass `&Runtime` to the
//! interpreter.

#[cfg(test)]
use crate::approvals::ApprovalToken;
use crate::approvals::Approver;
use crate::cache::{build_cache_key, CacheKey, CacheKeyInput};
use crate::calibration::CalibrationStore;
use crate::errors::RuntimeError;
use crate::http::HttpClient;
use crate::human::HumanInteractor;
use crate::io::{IoRuntime, IoToolPolicy};
use crate::llm::LlmRegistry;
use crate::models::ModelCatalog;
#[cfg(test)]
use crate::models::RegisteredModel;
use crate::prompt_cache::PromptCache;
#[cfg(feature = "python")]
use crate::python_ffi::{PythonRuntime, PythonSandboxProfile};
use crate::queue::QueueRuntime;
use crate::record::Recorder;
use crate::replay::ReplaySource;
use crate::secrets::SecretRuntime;
use crate::store::StoreManager;
use crate::tools::ToolRegistry;
use crate::tracing::{now_ms, Tracer};
use crate::usage::LlmUsageLedger;
use corvid_trace_schema::TraceEvent;
#[cfg(test)]
use corvid_trace_schema::WRITER_INTERPRETER;
#[cfg(test)]
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

pub use builder::RuntimeBuilder;
pub use speech_calls::{AudioInput, TranscriptSegment, TranscriptStream};
pub use image_generation::{ImageModel, OpenAiPainter, Painter};
pub use job_journal::{already_journaled, already_journaled_blocking};
pub(crate) use job_journal::{call_label, CallLabel};
pub use speech_synthesis::{OpenAiSpeaker, Speaker, SpeechModel};
pub use media_kind::{audio_media_type, image_media_type, media_answer_mismatch, MEDIA_RESPONSE_FORMAT};
pub use transcription_calls::{OpenAiTranscriber, Transcriber, TranscriptionModel};
pub use tokenizer_calls::{TokenizerInput, TokenizerOutput};
pub use llm_dispatch::{bounded_usage, estimate_tokens, reply_text_bytes, is_mcp_call_tool, is_native_runtime_tool, is_stdlib_secret_value_tool, DEFAULT_COMPLETION_TOKEN_ESTIMATE};

mod builder;
mod connector_dispatch;
mod connector_stream;
pub use connector_stream::ConnectorEventStream;
mod crypto_tools;
mod http_trace;
mod io;
mod path;
mod protocol_dispatch;
mod uuid;
mod jobs;
mod job_journal;
mod paid_calls;
mod batch_calls;
mod llm_dispatch;
mod python_dispatch;
mod embedding_calls;
mod model_calls;
mod local_model_errors;
mod model_catalog;
mod speech_calls;
mod image_generation;
mod image_tokens;
pub use image_tokens::IMAGE_CEILING_PASSED_EVENT;
mod media_generation;
mod media_kind;
mod rerank_calls;
mod unusable_replies;
mod speech_synthesis;
mod transcription_calls;
mod tokenizer_calls;
mod replay_reports;
mod store_dispatch;
mod table_replay;

pub(super) const APPROVAL_TOKEN_SCOPE_ONE_TIME: &str = "one_time";
pub(super) const APPROVAL_TOKEN_TTL_MS: u64 = 5 * 60 * 1000;

#[derive(Clone)]
pub struct Runtime {
    /// A `test` may settle the notice that a `try ... else` fallback
    /// answered for a prompt with no recorded answer: a test often takes
    /// the fallback on purpose, and one that checks the answer is told
    /// nothing. Everywhere else the notice is said as the fallback answers.
    fallback_notices_held_for_tests: bool,
    /// How many times each protocol callsite has executed in THIS run,
    /// giving every invocation of a callsite a distinct identity so a
    /// loop does not collapse into one intent. A resumed run re-executes
    /// the agent from the start, so the counts rebuild deterministically
    /// and a resume re-finds its own intents rather than creating new
    /// ones — which is why this is per-run state and not durable state.
    /// `Arc` so a cloned `Runtime` keeps counting the SAME run — a clone
    /// represents the same execution, not a fresh one.
    protocol_invocations: Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
    tools: ToolRegistry,
    llms: LlmRegistry,
    /// The program's declared embedding models, by name (embeddings E1),
    /// registered when the program starts and shared by every clone.
    embedding_models: Arc<std::sync::RwLock<std::collections::HashMap<String, Arc<embedding_calls::EmbeddingModel>>>>,
    /// The program's declared transcription models, by name (AI breadth B1).
    transcription_models: Arc<std::sync::RwLock<std::collections::HashMap<String, Arc<transcription_calls::TranscriptionModel>>>>,
    /// The program's declared speech models, by name (AI breadth B2).
    speech_models: Arc<std::sync::RwLock<std::collections::HashMap<String, Arc<speech_synthesis::SpeechModel>>>>,
    /// The program's declared image models, by name (AI breadth B3).
    image_models: Arc<std::sync::RwLock<std::collections::HashMap<String, Arc<image_generation::ImageModel>>>>,
    /// The `(database, table)` pairs whose embedding columns' recorded
    /// models this run has checked (embeddings E3b), so each is read once.
    pub(crate) checked_embedding_tables: Arc<std::sync::Mutex<std::collections::HashSet<(String, String)>>>,
    /// The numbered tables found, once a run, to be stored so that a
    /// number is never given twice (database and table name).
    pub(crate) checked_numbered_tables: Arc<std::sync::Mutex<std::collections::HashSet<(String, String)>>>,
    approver: Arc<dyn Approver>,
    human: Arc<dyn HumanInteractor>,
    tracer: Tracer,
    recorder: Option<Arc<Recorder>>,
    mode: RuntimeMode,
    replay_error: Option<RuntimeError>,
    /// Default model name applied when a prompt call doesn't specify one.
    /// Empty string means "no default; require per-call override".
    default_model: String,
    model_catalog: ModelCatalog,
    model_catalog_error: Option<RuntimeError>,
    /// The live fan-out progress of the run this runtime serves, when a
    /// caller watches it (live fan-out progress FP-1). Every branch's runtime
    /// is a clone, so nested groups report to the same run.
    run_progress: Option<Arc<crate::run_progress::RunProgress>>,
    /// The declared time limit of the request this run answers, with its
    /// clock, when it has one: every branch's runtime is a clone, so the
    /// whole run is stopped by it.
    request_stop: Option<Arc<crate::request_stop::RequestStop>>,
    /// The table rows a reversible action's run changed, so the change can
    /// be undone (agent activity AA-2).
    change_log: Option<Arc<crate::change_log::ChangeLog>>,
    /// The prices the program declares on its models, by model name (model
    /// prices MP-1). Kept apart from `model_catalog`, which routing and
    /// failover read, so declaring a price changes what a call costs and
    /// never which model a call reaches.
    declared_prices: Arc<std::sync::RwLock<std::collections::HashMap<String, crate::model_declarations::DeclaredPrice>>>,
    /// The program's declared language models as routing candidates
    /// (declared model routing DM-1), beneath the `corvid.toml` catalog.
    declared_routing: Arc<std::sync::RwLock<ModelCatalog>>,
    rollout_state: Arc<AtomicU64>,
    calibration: CalibrationStore,
    prompt_cache: PromptCache,
    stores: StoreManager,
    usage_ledger: LlmUsageLedger,
    /// One run's own model calls, beside the server-wide `usage_ledger`,
    /// so the person's record of that run says what it cost. The same
    /// records, never a second costing.
    run_usage: Option<LlmUsageLedger>,
    /// Provider tokens kept at sign-in (user credentials C2), in memory.
    pub(crate) caller_tokens: crate::caller_tokens::CallerTokens,
    /// Data keys read for encrypted databases (encryption at rest K3).
    pub(crate) data_keys: crate::data_keys::DataKeys,
    http: HttpClient,
    /// Slice 33S2a: policy carrying the configured `[http] allow`
    /// list + the always-on SSRF block. The `http_*` tool-
    /// dispatch interception in `call_tool` checks every URL
    /// through this policy before any `HttpClient::send` runs.
    /// Default (unconfigured) makes every executing HTTP call
    /// fail closed.
    pub(super) http_policy: crate::http::HttpEgressPolicy,
    /// The certificate authorities `[http] trust` names. The model,
    /// embedding, speech, image and transcription clients made after the
    /// runtime is built (when the program registers its declared models)
    /// trust them too.
    pub(super) http_trust: crate::http_trust::HttpTrust,
    io: IoRuntime,
    /// Slice 33S1a: policy carrying the configured `[io] root`
    /// from `corvid.toml`. The `io.*` tool-dispatch interception
    /// in `call_tool` resolves every caller-supplied path
    /// through this policy before any `IoRuntime` method runs.
    /// Default (unconfigured) makes every executing file-I/O
    /// call fail closed.
    pub(super) io_policy: IoToolPolicy,
    /// Slice 46g: optional embedding provider for the executing
    /// `rag_ingest` / `rag_search` stdlib tools. `None` means
    /// lexical-only retrieval.
    pub(super) rag_embedder: Option<std::sync::Arc<dyn crate::rag::RagEmbedder>>,
    /// Slice 46f: configured MCP servers + cached connections for
    /// the executing `mcp_call` tool.
    pub(super) mcp: crate::mcp::McpRuntime,
    /// Slice 33S3b: registry of open SQLite connections keyed by
    /// handle id. The `Runtime::db_open_tool` /
    /// `db_query_tool` / `db_execute_tool` dispatch methods (the
    /// typed-Value path the interpreter uses for the three
    /// executing `db_*` stdlib tools from `std/db.cor`) talk to
    /// this registry on the program's behalf. Cloned on every
    /// `Runtime::with_tracer` call via the registry's internal
    /// `Arc` so all clones share the same backing slotmap and
    /// the same write-quarantine flag.
    pub(super) db_registry: crate::db::DbHandleRegistry,
    /// One open handle per table database location (B09), shared by
    /// clones so every operation on a database uses one connection.
    pub(crate) table_databases: crate::tables::TableDatabases,
    pub(crate) secrets: SecretRuntime,
    /// In-memory cache shared across Runtime clones (worker pools,
    /// per-job tracer swaps). The stdlib cache tools lock it per
    /// operation.
    cache: std::sync::Arc<std::sync::Mutex<crate::cache::CacheRuntime>>,
    queue: QueueRuntime,
    /// Slice 52g-3c: the deployment-selected connector execution mode,
    /// set once at build time and immutable for the process. `None`
    /// means no mode was selected; a program that declares connectors
    /// refuses to start in that case (the selection is a consequential
    /// choice with no default). The VM reads this at connector-operation
    /// dispatch to decide mock vs replay vs real.
    connector_mode: Option<corvid_ast::ConnectorMode>,
    /// Slice 52g-3c-4: real-mode connector HTTP dispatch specs keyed by
    /// operation tool name (`Arc` so `Runtime` clones stay cheap). Read
    /// by the connector branch in `call_tool` when a call targets a
    /// connector operation in `real` mode.
    connector_calls: std::sync::Arc<
        std::collections::HashMap<String, crate::connectors::ConnectorHttpSpec>,
    >,
    /// The program's imported Python functions, keyed by tool name, read
    /// by the Python branch of `call_tool`. Installed by the builder, and
    /// by the interpreter for the program it runs (`install_python_calls`);
    /// shared across `Runtime` clones.
    python_calls: std::sync::Arc<std::sync::RwLock<crate::python_calls::PythonCalls>>,
    /// The Python shared library `[python] library` or `[python] bundle`
    /// names in the `corvid.toml` the program runs with (`None` for
    /// `"found"`, no line, or a bundle on the interpreter), or why that
    /// line cannot be used. Read before the first Python call and by the
    /// start check.
    python_library: Result<Option<crate::python_bundle::DeclaredPython>, String>,
    /// Slice 52g-3c-5: per-connector client-side rate-limit windows
    /// (`connector name -> (window_start_ms, count)`), shared across
    /// `Runtime` clones. Consulted before a real request is sent so an
    /// exceeded limit fails the call rather than flooding the provider.
    connector_rate_state:
        std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, (u64, u64)>>>,
    /// Slice 52h-2: the durable job this run is executing under, when
    /// any. A verified provider protocol is only executable inside a
    /// durable job, because its intent must survive a restart — the
    /// job's checkpoints are where each protocol transition is recorded
    /// and resumed from. `None` for ordinary (non-durable) runs, which
    /// is what makes "a protocol operation requires a durable job"
    /// enforceable rather than advisory.
    durable_job: Option<DurableJobContext>,
    /// The lease this run's worker holds on its job, when it runs as one
    /// (`crate::held_lease`): what tells the run its worker lost the job,
    /// so the run stops.
    job_lease: Option<crate::held_lease::LeaseSignal>,
    /// The record of the request held for approval this run is a run of,
    /// when it is one (`crate::held_record`): what the request did is
    /// served from it, so each approval's run does it once.
    held_record: Option<std::sync::Arc<crate::held_record::HeldRecord>>,
    /// Every committed table write, announced for live subscriptions
    /// (B14). Clones of a `Runtime` share it, so a server's runs feed one
    /// stream.
    pub(crate) table_commits: tokio::sync::broadcast::Sender<crate::tables::TableCommit>,
    /// This process's tag on the commits it shares through Postgres, so
    /// it can skip its own when they come back (B14 RT-6).
    pub(crate) instance_id: std::sync::Arc<str>,
}

/// The durable job a run is executing under (slice 52h-2): the SQLite
/// queue handle plus this run's job id. Cloned cheaply with `Runtime`.
#[derive(Clone)]
pub struct DurableJobContext {
    pub queue: std::sync::Arc<crate::queue::DurableQueueRuntime>,
    pub job_id: String,
    conversation_counts: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
    /// The job's journaled call results, read once per attempt (batch
    /// requests BR-1): label to recorded result.
    journal: std::sync::Arc<std::sync::Mutex<Option<std::collections::HashMap<String, serde_json::Value>>>>,
    /// The job's recorded table writes, read once per attempt from each
    /// database it writes to (`crate::tables::job_record`).
    pub(crate) table_records: crate::tables::JobTableRecords,
    /// What those writes are recorded under, read once per attempt.
    record_names: std::sync::Arc<std::sync::OnceLock<crate::queue::RecordNames>>,
}

impl DurableJobContext {
    /// What this job's table writes are recorded under in the program's
    /// own database: its queue and its number (`crate::queue::identity`).
    pub(crate) fn record_names(&self) -> Result<&crate::queue::RecordNames, crate::RuntimeError> {
        if self.record_names.get().is_none() {
            let _ = self.record_names.set(self.queue.record_names(&self.job_id)?);
        }
        Ok(self.record_names.get().expect("set above"))
    }

    /// Separate repeated calls at the same source location within one job attempt.
    pub fn conversation_label(&self, fingerprint: String) -> String {
        let mut counts = self.conversation_counts.lock().unwrap();
        let occurrence = counts.entry(fingerprint.clone()).or_default();
        *occurrence += 1;
        format!("prompt/{fingerprint}/{occurrence}")
    }
}

#[derive(Clone)]
enum RuntimeMode {
    Live,
    Replay(ReplaySource),
}

impl Runtime {
    /// Slice 46e: a clone of this runtime writing through a
    /// buffered per-arm tracer for `parallel:` blocks. Unlike
    /// [`Runtime::with_tracer`], this does NOT rebuild the
    /// recorder or re-emit schema headers — arm buffers flush into
    /// the middle of the parent trace, which already carries them.
    pub fn with_arm_tracer(&self, tracer: crate::tracing::Tracer) -> Runtime {
        let mut clone = self.clone();
        clone.tracer = tracer;
        clone
    }

    /// A clone of this runtime whose fan-out reports its progress live to
    /// `progress` (live fan-out progress FP-1).
    pub fn with_run_progress(&self, progress: Arc<crate::run_progress::RunProgress>) -> Runtime {
        let mut clone = self.clone();
        clone.run_progress = Some(progress);
        clone
    }

    /// The live progress this runtime's fan-out reports to, if watched.
    pub fn run_progress(&self) -> Option<&Arc<crate::run_progress::RunProgress>> {
        self.run_progress.as_ref()
    }

    /// A clone of this runtime whose run is held to `stop`, its request's
    /// time limit.
    pub fn with_request_stop(&self, stop: Arc<crate::request_stop::RequestStop>) -> Runtime {
        let mut clone = self.clone();
        clone.request_stop = Some(stop);
        clone
    }

    /// The time limit this runtime's run is held to, if its request has one.
    pub fn request_stop(&self) -> Option<&Arc<crate::request_stop::RequestStop>> {
        self.request_stop.as_ref()
    }

    /// A clone of this runtime that records the table rows its run changes
    /// into `log` (agent activity AA-2).
    pub fn with_change_log(&self, log: Arc<crate::change_log::ChangeLog>) -> Runtime {
        let mut clone = self.clone();
        clone.change_log = Some(log);
        clone
    }

    /// The change log this runtime's table writes are recorded into, if any.
    pub fn change_log(&self) -> Option<&Arc<crate::change_log::ChangeLog>> {
        self.change_log.as_ref()
    }

    /// A clone of this runtime whose model calls are also recorded into
    /// `ledger`, the run's own, so what the run cost can be read once it
    /// ends ([`LlmUsageLedger::totals`]). Every branch's runtime is a
    /// clone, so a parallel group's calls count toward the same run.
    pub fn with_run_usage(&self, ledger: LlmUsageLedger) -> Runtime {
        let mut clone = self.clone();
        clone.run_usage = Some(ledger);
        clone
    }

    pub fn builder() -> RuntimeBuilder {
        RuntimeBuilder::default()
    }

    /// This runtime, letting a `test` settle the notice of a fallback for
    /// an unrecorded prompt by checking the answer: the runtime a check
    /// runs on.
    pub fn with_fallback_notices_held_for_tests(&self) -> Self {
        let mut clone = self.clone();
        clone.fallback_notices_held_for_tests = true;
        clone
    }

    /// Whether a `test` may settle a fallback's notice for an unrecorded
    /// prompt.
    pub fn fallback_notices_held_for_tests(&self) -> bool {
        self.fallback_notices_held_for_tests
    }

    /// Return a clone that shares the runtime's tools, providers,
    /// stores, policies, and tracing state but delegates approval
    /// requests to `approver`. HTTP servers use this to bind approval
    /// creation to the verified actor for one request.
    pub fn with_approver(&self, approver: Arc<dyn crate::approvals::Approver>) -> Self {
        let mut clone = self.clone();
        clone.approver = approver;
        clone
    }

    /// Return a new `Runtime` sharing every state-bearing field with
    /// `self` (tools, LLMs, approver, stores, rollout state, …) but
    /// emitting trace events to `tracer` instead of `self.tracer`.
    /// Slice `35V2-P38-C-2` uses this to open a per-job JSONL trace
    /// for `@replayable` durable-queue runs without rebuilding the
    /// surrounding runtime stack. The recorder is rebuilt from the
    /// new tracer so the freshly-opened file carries its own schema
    /// header + initial seed-read, mirroring the construction path
    /// in `RuntimeBuilder::build`.
    pub fn with_tracer(&self, tracer: Tracer) -> Self {
        self.with_tracer_naming_source(tracer, None)
    }

    /// [`Runtime::with_tracer`], with the new trace's header naming the
    /// program it is a run of, so `corvid replay` finds it without being
    /// told (see [`RuntimeBuilder::trace_source`]). `corvid serve` records
    /// each request this way.
    pub fn with_tracer_naming_source(&self, tracer: Tracer, source_path: Option<String>) -> Self {
        let recorder = Recorder::for_tracer(&tracer, corvid_trace_schema::WRITER_INTERPRETER)
            .map(|recorder| Arc::new(recorder.with_source_path(source_path)));
        if let Some(rec) = &recorder {
            rec.emit_schema_header();
            let seed = self
                .rollout_state
                .load(std::sync::atomic::Ordering::Relaxed);
            rec.emit_seed_read("rollout_default_seed", seed);
        }
        Self {
            tracer,
            recorder,
            ..self.clone()
        }
    }

    // ---- accessors used by the interpreter ----

    pub fn tools(&self) -> &ToolRegistry {
        &self.tools
    }

    /// Slice 52h-2: a clone of this runtime bound to a durable job, so
    /// verified provider protocols invoked during the run record their
    /// intent + transitions as that job's checkpoints. The job executor
    /// installs this before running an agent body.
    pub fn with_durable_job(
        &self,
        queue: std::sync::Arc<crate::queue::DurableQueueRuntime>,
        job_id: impl Into<String>,
    ) -> Self {
        let mut clone = self.clone();
        clone.durable_job = Some(DurableJobContext {
            queue,
            job_id: job_id.into(),
            conversation_counts: Default::default(),
            journal: Default::default(),
            table_records: Default::default(),
            record_names: Default::default(),
        });
        clone
    }

    /// A clone of this runtime whose run is told when its worker loses
    /// the lease on the job it runs.
    pub fn with_job_lease(&self, lease: crate::held_lease::LeaseSignal) -> Self {
        let mut clone = self.clone();
        clone.job_lease = Some(lease);
        clone
    }

    /// The lease this run's worker holds on its job, if it runs as one.
    pub fn job_lease(&self) -> Option<&crate::held_lease::LeaseSignal> {
        self.job_lease.as_ref()
    }

    /// Returns when this run's worker loses the lease on its job, and
    /// never for a run that is no job's: race a job's work against it.
    pub async fn job_lease_lost(&self) {
        match &self.job_lease {
            Some(lease) => lease.lost().await,
            None => std::future::pending().await,
        }
    }

    /// The durable job this run executes under, if any (slice 52h-2).
    pub fn durable_job(&self) -> Option<&DurableJobContext> {
        self.durable_job.as_ref()
    }

    /// A clone of this runtime bound to the record of the request held
    /// for approval it runs (`crate::held_record`): on the request's first
    /// run, and on each approval's run.
    pub fn with_held_record(&self, record: std::sync::Arc<crate::held_record::HeldRecord>) -> Self {
        let mut clone = self.clone();
        clone.held_record = Some(record);
        clone
    }

    /// The held request's record this run is bound to, if any.
    pub fn held_record(&self) -> Option<&crate::held_record::HeldRecord> {
        self.held_record.as_deref()
    }

    /// The deployment-selected connector execution mode (slice 52g-3c),
    /// immutable for the process. `None` means none was selected — a
    /// program with connectors refuses to start before reaching the VM,
    /// so at dispatch time the VM treats `None` alongside connectors as
    /// an internal invariant violation. The VM reads this to choose mock
    /// / replay / real dispatch for a connector operation.
    pub fn connector_mode(&self) -> Option<corvid_ast::ConnectorMode> {
        self.connector_mode
    }

    /// Whether outbound-network egress is explicitly permitted (a
    /// non-empty `[http] allow` list). The connector startup check reads
    /// this to gate `real` mode — a connector never reaches the network
    /// by default.
    pub fn egress_configured(&self) -> bool {
        self.http_policy.is_configured()
    }

    /// Whether `name` is a connector operation, so a failure names it as
    /// one, as the interpreter does.
    pub(crate) fn is_connector_call(&self, name: &str) -> bool {
        self.connector_calls.contains_key(name)
    }

    /// The `on failure` variant of connector operation `name`, and whether
    /// it carries the reason; `None` for an operation without one.
    pub(crate) fn connector_failure_variant(&self, name: &str) -> Option<(String, bool)> {
        self.connector_calls.get(name).and_then(|spec| spec.on_failure.clone())
    }

    /// Why the project's HTTP policy refuses `url`, or `None` when it is
    /// allowed. The same check every outbound request runs; the
    /// connector startup check asks it once per connector `base_url`.
    pub fn egress_refusal(&self, url: &str) -> Option<String> {
        self.http_policy.check(url).err().map(|err| match err {
            RuntimeError::ToolFailed { message, .. } => message,
            other => other.to_string(),
        })
    }

    /// Whether a named secret resolves right now (slice 52g-3c). Used by
    /// the connector startup check to validate that a `real`-mode
    /// connector's `secret(...)` references are satisfiable before the
    /// backend starts. Only the presence is returned — never the value.
    pub fn secret_present(&self, name: &str) -> bool {
        self.secrets
            .read_env(name)
            .map(|read| read.present)
            .unwrap_or(false)
    }

    /// Whether this runtime is replaying from a recorded trace (slice
    /// 52g-3c). The connector startup check reads this to gate `replay`
    /// mode — replay must serve from a recorded interaction and never
    /// fall through to a real call.
    pub fn has_replay_source(&self) -> bool {
        matches!(self.mode, RuntimeMode::Replay(_))
    }

    /// Read-only handle to the LLM adapter registry. Mirrors
    /// `stores()`. Used by the replay-quarantine integration corpus
    /// (slice `35V2-P38-C-6`) to assert the wrap fires; production
    /// callers go through `Runtime::call_llm` instead, which routes
    /// through the substitution path before reaching the registry.
    pub fn llms(&self) -> &LlmRegistry {
        &self.llms
    }

    /// Read-only handle to the HTTP client. Mirrors `stores()`.
    pub fn http(&self) -> &HttpClient {
        &self.http
    }

    /// Read-only handle to the IO runtime. Mirrors `stores()`.
    pub fn io(&self) -> &IoRuntime {
        &self.io
    }

    /// Slice 33S3b — read-only handle to the SQLite handle registry.
    /// Mirrors `stores()` / `http()` / `io()`. Used by the
    /// replay-quarantine integration corpus to assert the wrap
    /// fires; production callers go through `Runtime::db_open_tool`
    /// / `db_query_tool` / `db_execute_tool`, which route through
    /// the replay substitution path before reaching the registry.
    pub fn db_registry(&self) -> &crate::db::DbHandleRegistry {
        &self.db_registry
    }

    pub fn tracer(&self) -> &Tracer {
        &self.tracer
    }

    /// The model that answers a call sent to `selected`: the model
    /// itself, or the default model when the call names none. A fact
    /// declared for a model, such as its context window, is looked up by
    /// this name on both tiers, so a prompt the default model answers is
    /// held to the default model's declaration.
    pub fn answering_model<'a>(&'a self, selected: &'a str) -> &'a str {
        if selected.is_empty() {
            self.default_model()
        } else {
            selected
        }
    }

    pub fn default_model(&self) -> &str {
        if self.default_model.is_empty() {
            if let RuntimeMode::Replay(source) = &self.mode {
                return source.next_model().unwrap_or("");
            }
        }
        &self.default_model
    }

    pub fn cache_key(&self, input: CacheKeyInput) -> Result<CacheKey, RuntimeError> {
        let key = build_cache_key(input)?;
        self.emit_host_event(
            "std.cache.key",
            serde_json::json!({
                "namespace": key.namespace,
                "subject": key.subject,
                "fingerprint": key.fingerprint,
                "effect_key": key.effect_key,
                "provenance_key": key.provenance_key,
            }),
        );
        Ok(key)
    }

    #[cfg(feature = "python")]
    pub fn call_python_function(
        &self,
        module: &str,
        function: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.call_python_function_with_policy(
            module,
            function,
            args,
            &PythonSandboxProfile::unsafe_all(),
        )
    }

    #[cfg(feature = "python")]
    pub fn call_python_function_with_policy(
        &self,
        module: &str,
        function: &str,
        args: Vec<serde_json::Value>,
        policy: &PythonSandboxProfile,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.emit_python_event(
            "python.call",
            serde_json::json!({
                "module": module,
                "function": function,
                "args": args,
            }),
        );
        match PythonRuntime::new().call_function_with_policy(module, function, &args, policy) {
            Ok(value) => {
                self.emit_python_event(
                    "python.result",
                    serde_json::json!({
                        "module": module,
                        "function": function,
                        "result": value.clone(),
                    }),
                );
                Ok(value)
            }
            Err(err) => {
                self.emit_python_event(
                    "python.error",
                    serde_json::json!({
                        "module": module,
                        "function": function,
                        "error": err.to_string(),
                    }),
                );
                Err(err)
            }
        }
    }

    #[cfg(feature = "python")]
    fn emit_python_event(&self, name: &str, payload: serde_json::Value) {
        if !self.tracer.is_enabled() {
            return;
        }
        self.tracer.emit(TraceEvent::HostEvent {
            ts_ms: now_ms(),
            run_id: self.tracer.run_id().to_string(),
            name: name.to_string(),
            payload,
        });
    }

    /// Record a named host-side event with a JSON payload. Host events
    /// are classified as dispatch metadata, so replay skips them — safe
    /// for observability records (e.g. `parallel.scheduled`, slice
    /// 52d-1) that must not perturb replay.
    pub fn emit_host_event(&self, name: &str, payload: serde_json::Value) {
        if !self.tracer.is_enabled() {
            return;
        }
        self.tracer.emit(TraceEvent::HostEvent {
            ts_ms: now_ms(),
            run_id: self.tracer.run_id().to_string(),
            name: name.to_string(),
            payload,
        });
    }

    /// Record the `connector.invocation` evidence of one connector call:
    /// the connector, operation, mode, declared effects and whether the
    /// call returned a value, never its arguments or payload. Both tiers
    /// call this after each connector call, so the record is the same
    /// whichever tier ran it.
    pub fn record_connector_invocation(
        &self,
        connector: &str,
        operation: &str,
        mode: corvid_ast::ConnectorMode,
        effects: &[String],
        ok: bool,
    ) {
        self.emit_host_event(
            "connector.invocation",
            serde_json::json!({
                "connector": connector,
                "operation": operation,
                "mode": mode.as_str(),
                "effects": effects,
                "outcome": if ok { "ok" } else { "error" },
            }),
        );
    }

    /// Record the `connector.invocation` evidence of a call to connector
    /// operation `name` in the selected mode, from its installed spec.
    /// Native code records through this; it does nothing for a name that
    /// is not a connector operation.
    pub(crate) fn record_connector_call(&self, name: &str, ok: bool) {
        if let (Some(spec), Some(mode)) = (self.connector_calls.get(name), self.connector_mode) {
            self.record_connector_invocation(&spec.connector, &spec.operation, mode, &spec.effects, ok);
        }
    }
}

#[cfg(test)]
#[path = "tests/secrets_cache.rs"]
mod secrets_cache_tests;

#[cfg(test)]
#[path = "tests/io_http.rs"]
mod io_http_tests;

#[cfg(test)]
#[path = "tests/llm.rs"]
mod llm_tests;

#[cfg(test)]
#[path = "tests/image_tokens.rs"]
mod image_tokens_tests;

#[cfg(test)]
#[path = "tests/approvals.rs"]
mod approvals_tests;

#[cfg(all(test, feature = "python"))]
#[path = "tests/python.rs"]
mod python_tests;

#[cfg(test)]
#[path = "tests/store.rs"]
mod store_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::ProgrammaticApprover;
    use crate::llm::mock::MockAdapter;
    use serde_json::json;
    use std::sync::Arc;

    pub(super) fn rt() -> Runtime {
        Runtime::builder()
            .tool("double", |args| async move {
                let n = args[0].as_i64().unwrap();
                Ok(json!(n * 2))
            })
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .llm(Arc::new(
                MockAdapter::new("mock-1").reply("greet", json!("hi")),
            ))
            .default_model("mock-1")
            .build()
    }

    #[test]
    fn queue_jobs_emit_lifecycle_trace_events() {
        let dir = tempfile::tempdir().unwrap();
        let trace_path = dir.path().join("queue.jsonl");
        let r = Runtime::builder()
            .tracer(Tracer::open_path(&trace_path, "queue-run"))
            .build();

        let job = r
            .enqueue_job(
                "embed",
                json!({"doc": "a"}),
                2,
                0.5,
                Some("llm+io".to_string()),
                Some("trace:abc".to_string()),
            )
            .unwrap();
        let canceled = r.cancel_job(&job.id).unwrap();
        assert_eq!(canceled.status, crate::queue::QueueJobStatus::Canceled);

        let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
        assert!(events.iter().any(|event| matches!(
            event,
            TraceEvent::HostEvent { name, payload, .. }
                if name == "std.queue.enqueue"
                    && payload["task"] == "embed"
                    && payload["max_retries"] == 2
                    && payload["effect_summary"] == "llm+io"
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            TraceEvent::HostEvent { name, payload, .. }
                if name == "std.queue.cancel"
                    && payload["id"] == job.id
                    && payload["status"] == "canceled"
        )));
    }

    #[test]
    fn explicit_runtime_catalog_enables_capability_selection() {
        let runtime = Runtime::builder()
            .model(
                RegisteredModel::new("cheap-basic")
                    .capability("basic")
                    .cost_per_token_in(0.000001)
                    .cost_per_token_out(0.000001),
            )
            .model(
                RegisteredModel::new("cheap-expert")
                    .capability("expert")
                    .cost_per_token_in(0.000002)
                    .cost_per_token_out(0.000001),
            )
            .build();

        let selected = runtime
            .select_cheapest_model_for_capability("expert", 100, 50)
            .unwrap();
        assert_eq!(selected.model, "cheap-expert");
        assert_eq!(selected.capability_picked.as_deref(), Some("expert"));
    }

    fn priced_declaration(name: &str, input: f64, output: f64) -> crate::model_declarations::ModelDeclaration {
        crate::model_declarations::ModelDeclaration {
            name: name.into(),
            provider: None,
            model_id: None,
            embeds: None,
            transcribes: false,
            speaks: None,
            voice: None,
            draws: None,
            size: None,
            quality: None,
            routing: Default::default(),
            context_window: None,
            price: Some(crate::model_declarations::DeclaredPrice {
                input_per_million: corvid_decimal::Decimal::from_float(input).unwrap(),
                output_per_million: corvid_decimal::Decimal::from_float(output).unwrap(),
                cache_read_per_million: None,
                cache_write_per_million: None,
                batch_per_million: None,
            }),
        }
    }

    /// A declared price prices a call (model prices MP-1); a model priced by
    /// nothing costs $0; and a `corvid.toml` price overrides the declared
    /// one, while an entry that gives no price leaves it.
    /// A billed provider's model with no price is refused under a budget
    /// (model prices MP-2); a priced one, a mock and a local model are not.
    #[test]
    fn an_unpriced_billed_model_is_refused_and_others_are_not() {
        let runtime = Runtime::builder()
            .llm(Arc::new(crate::llm::openai::OpenAiAdapter::new("not-a-key")))
            .llm(Arc::new(crate::llm::mock::MockAdapter::new("mock-model")))
            .build();
        match runtime.require_billed_price("gpt-4o-mini", true) {
            Err(RuntimeError::UnpricedModelUnderBudget { model, provider, price_fields }) => {
                assert_eq!(model, "gpt-4o-mini");
                assert_eq!(provider, "OpenAI");
                assert_eq!(price_fields, ["input_cost_per_million", "output_cost_per_million"]);
            }
            other => panic!("expected the unpriced call refused, got {other:?}"),
        }
        assert!(runtime.require_billed_price("mock-model", true).is_ok());

        runtime.register_model_declaration(&priced_declaration("gpt-4o-mini", 0.15, 0.60));
        assert!(runtime.require_billed_price("gpt-4o-mini", true).is_ok());

        // A declared model reaches its provider through its own adapter, so
        // the provider it forwards to is the one that bills.
        let declared = crate::model_declarations::ModelDeclaration {
            name: "fast".into(),
            provider: Some("openai".into()),
            model_id: Some("gpt-4o-mini".into()),
            embeds: None,
            transcribes: false,
            speaks: None,
            voice: None,
            draws: None,
            size: None,
            quality: None,
            routing: Default::default(),
            context_window: None,
            price: None,
        };
        runtime.register_model_declaration(&declared);
        assert!(matches!(runtime.require_billed_price("fast", true), Err(RuntimeError::UnpricedModelUnderBudget { .. })));
        let local = crate::model_declarations::ModelDeclaration {
            name: "nearby".into(),
            provider: Some("ollama".into()),
            model_id: Some("llama3.2".into()),
            embeds: None,
            transcribes: false,
            speaks: None,
            voice: None,
            draws: None,
            size: None,
            quality: None,
            routing: Default::default(),
            context_window: None,
            price: None,
        };
        runtime.register_model_declaration(&local);
        assert!(runtime.require_billed_price("nearby", true).is_ok());
    }

    /// A call under a budget can be charged at any model it moves to, so
    /// each needs a price; a call that never moves needs only its own.
    #[test]
    fn an_unpriced_fallback_is_refused_under_a_budget_where_a_call_can_move() {
        let runtime = Runtime::builder()
            .llm(Arc::new(crate::llm::openai::OpenAiAdapter::new("not-a-key")))
            .model(RegisteredModel::new("gpt-4o-mini").cost_per_token_in(0.000001).cost_per_token_out(0.000002).fall_back_to(["gpt-4o"]))
            .model(RegisteredModel::new("gpt-4o"))
            .build();
        match runtime.require_billed_price("gpt-4o-mini", true) {
            Err(RuntimeError::UnpricedModelUnderBudget { model, .. }) => assert_eq!(model, "gpt-4o"),
            other => panic!("expected the unpriced fallback refused, got {other:?}"),
        }
        assert!(runtime.require_billed_price("gpt-4o-mini", false).is_ok(), "a stream or a batch never moves");
    }

    #[test]
    fn a_call_is_priced_by_its_declaration_unless_the_catalog_prices_it() {
        let runtime = Runtime::builder()
            .model(RegisteredModel::new("configured").cost_per_token_in(0.000001).cost_per_token_out(0.000002))
            .model(RegisteredModel::new("described").capability("basic"))
            .build();
        runtime.register_model_declaration(&priced_declaration("fast", 0.15, 0.60));
        runtime.register_model_declaration(&priced_declaration("configured", 100.0, 100.0));
        runtime.register_model_declaration(&priced_declaration("described", 3.0, 15.0));

        let cost = |model: &str| {
            runtime.model_call_cost(model, crate::llm::TokenUsage { prompt_tokens: 1_000_000, completion_tokens: 1_000_000, ..Default::default() }).unwrap().to_float()
        };
        assert!((cost("fast") - 0.75).abs() < 1e-9, "{}", cost("fast"));
        assert!((cost("configured") - 3.0).abs() < 1e-9, "{}", cost("configured"));
        assert!((cost("described") - 18.0).abs() < 1e-9, "{}", cost("described"));
        assert_eq!(cost("unknown"), 0.0);
    }

    #[test]
    fn builder_can_load_model_catalog_from_project_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("corvid.toml"),
            r#"
[llm.models.haiku]
capability = "basic"
input_cost_per_million = 0.25
output_cost_per_million = 1.25

[llm.models.opus]
capability = "expert"
input_cost_per_million = 15
output_cost_per_million = 75
"#,
        )
        .unwrap();

        let runtime = Runtime::builder().model_catalog_root(dir.path()).build();
        let selected = runtime
            .select_cheapest_model_for_capability("expert", 10, 10)
            .unwrap();
        assert_eq!(selected.model, "opus");
    }

    /// Config location CL-1: a runtime reads only the configuration its
    /// runner names. A file beside it is read; a file that is not there
    /// leaves the declared prices; a root walks up from where it is named;
    /// and a broken file is an error every priced call reports, never an
    /// empty catalog.
    #[test]
    fn a_runtime_reads_only_the_configuration_its_runner_names() {
        let dir = tempfile::tempdir().unwrap();
        let priced = "[llm.models.haiku]
capability = \"basic\"
input_cost_per_million = 0.25
output_cost_per_million = 1.25
";
        std::fs::write(dir.path().join("corvid.toml"), priced).unwrap();

        let beside = Runtime::builder().model_catalog_file(dir.path().join("corvid.toml")).build();
        assert!(beside.model_prices("haiku").is_some(), "the named file is read");

        let absent = Runtime::builder().model_catalog_file(dir.path().join("nowhere.toml")).build();
        assert!(absent.model_prices("haiku").is_none() && absent.model_catalog_error().is_none(), "no file, no catalog, no error");

        let nested = dir.path().join("src");
        std::fs::create_dir(&nested).unwrap();
        let walked = Runtime::builder().model_catalog_root(&nested).build();
        assert!(walked.model_prices("haiku").is_some(), "a named root finds its project's file");

        let unnamed = Runtime::builder().build();
        assert!(unnamed.model_catalog().is_empty(), "nothing is discovered without a name");

        let broken_dir = tempfile::tempdir().unwrap();
        std::fs::write(broken_dir.path().join("corvid.toml"), "[llm.models.haiku
").unwrap();
        let broken = Runtime::builder().model_catalog_file(broken_dir.path().join("corvid.toml")).build();
        assert!(broken.model_catalog_error().is_some());
        let usage = crate::llm::TokenUsage { prompt_tokens: 10, completion_tokens: 10, ..Default::default() };
        assert!(broken.model_call_cost("haiku", usage).is_err(), "a broken file is never priced as absent");
    }

    #[test]
    fn describe_named_model_uses_runtime_catalog_when_available() {
        let runtime = Runtime::builder()
            .model(
                RegisteredModel::new("fast")
                    .capability("basic")
                    .cost_per_token_in(0.25)
                    .cost_per_token_out(0.5),
            )
            .build();

        let selected = runtime.describe_named_model("fast", 2, 3).unwrap();
        assert_eq!(selected.model, "fast");
        assert_eq!(selected.capability_picked.as_deref(), Some("basic"));
        assert!((selected.cost_estimate - 2.0).abs() < 1e-12);
    }

    #[test]
    fn rollout_extremes_choose_expected_variant() {
        let runtime = Runtime::builder().rollout_seed(7).build();
        assert!(!runtime.choose_rollout_variant(0.0).unwrap());
        assert!(runtime.choose_rollout_variant(100.0).unwrap());
    }

    #[test]
    fn rollout_seed_produces_stable_sequence_across_restarts() {
        let runtime_a = Runtime::builder().rollout_seed(12345).build();
        let runtime_b = Runtime::builder().rollout_seed(12345).build();

        let sequence_a: Vec<bool> = (0..8)
            .map(|_| runtime_a.choose_rollout_variant(37.5).unwrap())
            .collect();
        let sequence_b: Vec<bool> = (0..8)
            .map(|_| runtime_b.choose_rollout_variant(37.5).unwrap())
            .collect();

        assert_eq!(sequence_a, sequence_b);
    }

    #[test]
    fn builder_defaults_to_interpreter_trace_writer() {
        let runtime = Runtime::builder().build();
        assert_eq!(runtime.tracer().run_id(), "null");
        assert!(runtime.recorder().is_none());
        let builder = RuntimeBuilder::default();
        assert_eq!(builder.trace_schema_writer, WRITER_INTERPRETER);
    }

    #[test]
    fn differential_replay_builder_exposes_swap_model() {
        let builder = Runtime::builder()
            .differential_replay_from("trace.jsonl", "mock-2")
            .replay_model_swap("mock-3");
        assert_eq!(builder.replay_trace, Some(PathBuf::from("trace.jsonl")));
        assert_eq!(builder.replay_model_swap.as_deref(), Some("mock-3"));
    }
}
