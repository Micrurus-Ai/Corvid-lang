use super::{Runtime, RuntimeMode};
use crate::approvals::{Approver, StdinApprover};
use crate::calibration::CalibrationStore;
use crate::errors::RuntimeError;
use crate::db::DbHandleRegistry;
use crate::http::HttpClient;
use crate::human::{HumanInteractor, StdinHumanInteractor};
use crate::http::HttpEgressPolicy;
use crate::io::{IoRuntime, IoToolPolicy};
use crate::llm::{LlmAdapter, LlmRegistry};
use crate::models::{ModelCatalog, RegisteredModel};
use crate::prompt_cache::PromptCache;
use crate::queue::QueueRuntime;
use crate::record::Recorder;
use crate::replay::ReplaySource;
use crate::secrets::SecretRuntime;
use crate::store::StoreManager;
use crate::tools::ToolRegistry;
use crate::tracing::{fresh_run_id, Tracer};
use crate::usage::LlmUsageLedger;
use corvid_trace_schema::WRITER_INTERPRETER;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
pub struct RuntimeBuilder {
    tools: ToolRegistry,
    llms: LlmRegistry,
    approver: Option<Arc<dyn Approver>>,
    human: Option<Arc<dyn HumanInteractor>>,
    tracer: Option<Tracer>,
    caller_tokens: crate::caller_tokens::CallerTokens,
    pub(super) trace_schema_writer: &'static str,
    pub(super) trace_source: Option<String>,
    default_model: String,
    model_catalog: ModelCatalog,
    model_catalog_root: Option<PathBuf>,
    model_catalog_file: Option<PathBuf>,
    rollout_seed: Option<u64>,
    pub(super) replay_trace: Option<PathBuf>,
    pub(super) replay_model_swap: Option<String>,
    replay_mutation: Option<(usize, serde_json::Value)>,
    stores: StoreManager,
    /// Slice 33S1a: policy carrying the configured `[io] root`
    /// from `corvid.toml`. Threaded into `Runtime::io_policy`
    /// at build time. Defaults to an unconfigured policy that
    /// makes every executing file-I/O tool fail closed with the
    /// missing-config diagnostic.
    io_policy: IoToolPolicy,
    rag_embedder: Option<std::sync::Arc<dyn crate::rag::RagEmbedder>>,
    mcp: crate::mcp::McpRuntime,
    /// Slice 33S2a: policy carrying the configured `[http] allow`
    /// allowlist from `corvid.toml`. Threaded into
    /// `Runtime::http_policy` at build time. Defaults to an
    /// unconfigured policy that makes every executing HTTP tool
    /// fail closed with the missing-config diagnostic; SSRF
    /// block is always on regardless of allowlist contents.
    http_policy: HttpEgressPolicy,
    /// The certificate authorities `[http] trust` names, added to the
    /// built-in roots of the client `build()` makes. Defaults to the
    /// built-in roots only.
    http_trust: crate::http_trust::HttpTrust,
    /// Slice 33S2b: optional caller-supplied `HttpClient`. `None`
    /// (the default) means `build()` constructs a fresh
    /// `HttpClient::new()` with a standard reqwest backend. End-to-
    /// end tests inject a client built with `reqwest::Client`'s
    /// `.resolve(...)` DNS override so a publicly-named URL routes
    /// at the TCP layer to a loopback wiremock server — see the
    /// docstring on `HttpClient::with_reqwest_client` for why this
    /// is the no-shortcut alternative to a test-only SSRF carve-out.
    http_client_override: Option<HttpClient>,
    /// Slice 52g-3c: the deployment-selected connector execution mode.
    /// `None` means no mode was selected — a program that declares
    /// connectors then refuses to start (the selection is a consequential
    /// choice with no default). Set once at build time and immutable for
    /// the process (`Runtime::connector_mode`).
    connector_mode: Option<corvid_ast::ConnectorMode>,
    /// Slice 52g-3c-4: real-mode connector HTTP dispatch specs, keyed by
    /// the operation's tool name. Built from the IR at startup by the
    /// driver. Empty for programs with no connectors.
    connector_calls: std::collections::HashMap<String, crate::connectors::ConnectorHttpSpec>,
    /// The program's imported Python functions, keyed by tool name.
    python_calls: crate::python_calls::PythonCalls,
}

impl Default for RuntimeBuilder {
    fn default() -> Self {
        Self {
            tools: ToolRegistry::default(),
            llms: LlmRegistry::default(),
            approver: None,
            human: None,
            tracer: None,
            caller_tokens: crate::caller_tokens::CallerTokens::default(),
            trace_schema_writer: WRITER_INTERPRETER,
            trace_source: None,
            default_model: String::new(),
            model_catalog: ModelCatalog::default(),
            model_catalog_root: None,
            model_catalog_file: None,
            rollout_seed: None,
            replay_trace: None,
            replay_model_swap: None,
            replay_mutation: None,
            stores: StoreManager::default(),
            io_policy: IoToolPolicy::default(),
            rag_embedder: None,
            mcp: crate::mcp::McpRuntime::default(),
            http_policy: HttpEgressPolicy::default(),
            http_trust: crate::http_trust::HttpTrust::built_in_only(),
            http_client_override: None,
            connector_mode: None,
            connector_calls: std::collections::HashMap::new(),
            python_calls: crate::python_calls::PythonCalls::new(),
        }
    }
}

impl RuntimeBuilder {
    pub fn tool<F, Fut>(mut self, name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(Vec<serde_json::Value>) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<serde_json::Value, RuntimeError>> + Send + 'static,
    {
        self.tools.register(name, handler);
        self
    }

    /// Replace the builder's `ToolRegistry` wholesale.
    ///
    /// Use this to share a registry across multiple runtime instances
    /// constructed from the same host configuration — for example, the
    /// `corvid serve` slice 33Q1a wiring builds the main interpreter
    /// runtime AND the `bypass_runtime` that re-executes after `/approve`
    /// from the same set of cdylib-host tool handlers.
    /// `ToolRegistry` is `Clone` (handlers are `Arc<dyn Fn ...>`), so
    /// callers typically clone once per builder.
    pub fn tool_registry(mut self, tools: ToolRegistry) -> Self {
        self.tools = tools;
        self
    }

    /// Register the tool stand-ins the run honours (`switches`, decided
    /// by [`crate::test_switches::decide`]). This reads no test switch
    /// from the environment itself.
    ///
    /// `CORVID_TEST_MOCK_TOOLS` is a JSON object whose keys are tool
    /// names. Each value may be either a single JSON response or an array
    /// of responses consumed in FIFO order by that tool. A value that is
    /// not such an object replaces no tool, and standard error says so.
    ///
    /// `CORVID_TEST_MOCK_INT_TOOLS` is `name:value;name:value`: each named
    /// tool returns its number whatever it is given.
    pub fn tool_stand_ins(mut self, switches: &crate::test_switches::Honoured) -> Self {
        if let Some(raw) = switches.tool_answers() {
            match serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(raw) {
                Ok(map) => self.register_mock_tool_responses(map),
                Err(_) => eprintln!(
                    "corvid: `{}` is not a JSON object of tool names, so it replaces no tool",
                    crate::test_switches::TOOL_ANSWERS
                ),
            }
        }
        for (name, number) in switches.tool_numbers() {
            self.tools.register(name, move |_| async move { Ok(serde_json::json!(number)) });
        }
        self
    }

    fn register_mock_tool_responses(&mut self, map: serde_json::Map<String, serde_json::Value>) {
        for (name, value) in map {
            let queue = match value {
                serde_json::Value::Array(values) => values.into_iter().collect(),
                other => VecDeque::from([other]),
            };
            let responses = Arc::new(Mutex::new(queue));
            let tool_name = name.clone();
            self.tools.register(name, move |_| {
                let responses = Arc::clone(&responses);
                let tool_name = tool_name.clone();
                async move {
                    responses
                        .lock()
                        .unwrap()
                        .pop_front()
                        .ok_or_else(|| RuntimeError::ToolFailed {
                            tool: tool_name,
                            message: "CORVID_TEST_MOCK_TOOLS response queue exhausted".into(),
                        })
                }
            });
        }
    }

    pub fn llm(mut self, adapter: Arc<dyn LlmAdapter>) -> Self {
        self.llms.register(adapter);
        self
    }

    /// Slice 33S1a: install the parsed `[io] root` policy on the
    /// runtime. The executing file-I/O tools (`io_read_text` /
    /// `io_write_text` / `io_list_dir`) resolve every caller-
    /// supplied path through this policy. Default (when this
    /// setter isn't called) is an unconfigured policy that makes
    /// every executing file-I/O call fail closed with the
    /// missing-config diagnostic — the 33S0 security model.
    pub fn io_policy(mut self, policy: IoToolPolicy) -> Self {
        self.io_policy = policy;
        self
    }

    /// Slice 46f: install the configured MCP servers for the
    /// executing `mcp_call` tool. Servers are UNTRUSTED by default
    /// (calls go through the runtime approver); `trusted: true`
    /// mirrors `trust = "autonomous"` in corvid.toml.
    pub fn mcp_servers(
        mut self,
        servers: std::collections::HashMap<String, crate::mcp::McpServerConfig>,
    ) -> Self {
        self.mcp = crate::mcp::McpRuntime::new(servers);
        self
    }

    /// Slice 46g: install the embedding provider for the executing
    /// `rag_ingest` / `rag_search` stdlib tools. Without one,
    /// retrieval degrades honestly to lexical search.
    pub fn rag_embedder(
        mut self,
        embedder: std::sync::Arc<dyn crate::rag::RagEmbedder>,
    ) -> Self {
        self.rag_embedder = Some(embedder);
        self
    }

    /// Slice 33S2a: install the parsed `[http] allow` policy on
    /// the runtime. Every connector request checks its URL against
    /// the policy
    /// (always-on SSRF block + allowlist) before any
    /// `HttpClient::send` runs. Default (when this setter isn't
    /// called) is an unconfigured policy that makes every
    /// executing HTTP call fail closed with the missing-config
    /// diagnostic — the 33S0 security model.
    pub fn http_policy(mut self, policy: HttpEgressPolicy) -> Self {
        self.http_policy = policy;
        self
    }

    /// Install the certificate authorities `[http] trust` names, read and
    /// checked by [`crate::http_trust::HttpTrust::load`]. Every client
    /// `build()` makes or is given an adapter for trusts them besides the
    /// built-in roots: connectors, model providers, the embedder, MCP
    /// servers over HTTP, and the models the program declares later. It
    /// may be given before or after them. A client given with
    /// [`Self::http_client`] is the caller's own and keeps its own roots.
    pub fn http_trust(mut self, trust: crate::http_trust::HttpTrust) -> Self {
        self.http_trust = trust;
        self
    }

    /// Slice 52g-3c: select the connector execution mode for this
    /// process. `None` (the default, when this setter isn't called)
    /// means no mode was selected — a program that declares connectors
    /// then refuses to start rather than pick a mode silently. The
    /// selection is immutable once the runtime is built.
    pub fn connector_mode(mut self, mode: Option<corvid_ast::ConnectorMode>) -> Self {
        self.connector_mode = mode;
        self
    }

    /// Slice 52g-3c-4: install the real-mode connector HTTP dispatch
    /// specs (keyed by operation tool name). The driver derives these
    /// from the IR at startup. In mock/replay mode they are unused (mock
    /// evaluates the compiled payload in the VM; replay serves the
    /// recorded interaction), but installing them unconditionally keeps
    /// the wiring uniform.
    pub fn connector_calls(
        mut self,
        calls: std::collections::HashMap<String, crate::connectors::ConnectorHttpSpec>,
    ) -> Self {
        self.connector_calls = calls;
        self
    }

    /// Install the program's imported Python functions, from
    /// `python_calls::python_calls_from_ir` or, in a built program, the
    /// embedded `python_calls_from_json`. `call_tool` reaches each by its
    /// `python:` name, and `Runtime::check_python_at_start` checks them.
    pub fn python_calls(mut self, calls: crate::python_calls::PythonCalls) -> Self {
        self.python_calls = calls;
        self
    }

    /// Slice 33S2b: install a caller-supplied `HttpClient` instead
    /// of letting `build()` construct a default one. End-to-end
    /// tests use this to inject a reqwest client with
    /// `.resolve(host, addr)` DNS overrides pointing publicly-named
    /// URLs at a loopback wiremock server. Production callers
    /// generally do NOT call this — the default `HttpClient::new()`
    /// is correct for shipping binaries.
    pub fn http_client(mut self, client: HttpClient) -> Self {
        self.http_client_override = Some(client);
        self
    }

    pub fn approver(mut self, approver: Arc<dyn Approver>) -> Self {
        self.approver = Some(approver);
        self
    }

    pub fn human_interactor(mut self, human: Arc<dyn HumanInteractor>) -> Self {
        self.human = Some(human);
        self
    }

    pub fn tracer(mut self, tracer: Tracer) -> Self {
        self.tracer = Some(tracer);
        self
    }

    /// The program this run is of, written in the trace's header so a
    /// replay finds it. See [`Recorder::with_source_path`].
    pub fn trace_source(mut self, source_path: Option<String>) -> Self {
        self.trace_source = source_path;
        self
    }

    pub fn trace_schema_writer(mut self, writer: &'static str) -> Self {
        self.trace_schema_writer = writer;
        self
    }

    /// Open a JSONL trace file under `dir` with a fresh run id.
    pub fn trace_to(self, dir: &Path) -> Self {
        let tracer = Tracer::open(dir, fresh_run_id());
        self.tracer(tracer)
    }

    /// The store sign-in keeps people's provider tokens in (user
    /// credentials C2), shared with the server's auth context.
    pub fn caller_tokens(mut self, tokens: crate::caller_tokens::CallerTokens) -> Self {
        self.caller_tokens = tokens;
        self
    }

    pub fn default_model(mut self, model: impl Into<String>) -> Self {
        self.default_model = model.into();
        self
    }

    pub fn model(mut self, model: RegisteredModel) -> Self {
        self.model_catalog.register(model);
        self
    }

    pub fn model_catalog(mut self, catalog: ModelCatalog) -> Self {
        self.model_catalog = catalog;
        self
    }

    /// Read the model catalog (`[llm.models.*]`, which overrides declared
    /// prices) from the `corvid.toml` in `root` or its nearest parent: the
    /// interpreter's runners name their program's directory.
    pub fn model_catalog_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.model_catalog_root = Some(root.into());
        self
    }

    /// Read the model catalog from exactly `file`, when it exists: a native
    /// executable names the `corvid.toml` beside it.
    pub fn model_catalog_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.model_catalog_file = Some(file.into());
        self
    }

    pub fn stores(mut self, stores: StoreManager) -> Self {
        self.stores = stores;
        self
    }

    pub fn sqlite_store(mut self, path: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        self.stores = StoreManager::sqlite(path)?;
        Ok(self)
    }

    pub fn rollout_seed(mut self, seed: u64) -> Self {
        self.rollout_seed = Some(seed);
        self
    }

    pub fn replay_from(mut self, path: impl Into<PathBuf>) -> Self {
        self.replay_trace = Some(path.into());
        self
    }

    pub fn replay_model_swap(mut self, model: impl Into<String>) -> Self {
        self.replay_model_swap = Some(model.into());
        self
    }

    pub fn differential_replay_from(
        mut self,
        path: impl Into<PathBuf>,
        model: impl Into<String>,
    ) -> Self {
        self.replay_trace = Some(path.into());
        self.replay_model_swap = Some(model.into());
        self
    }

    pub fn mutation_replay_from(
        mut self,
        path: impl Into<PathBuf>,
        step_1based: usize,
        replacement: serde_json::Value,
    ) -> Self {
        self.replay_trace = Some(path.into());
        self.replay_mutation = Some((step_1based, replacement));
        self
    }

    pub fn build(self) -> Runtime {
        let mut model_catalog = self.model_catalog;
        // The Python the program's calls run on, as the `corvid.toml` it runs
        // with declares it: the same file the model catalog is read from, on
        // the interpreter and in a built program alike. Read whether or not
        // calls are installed yet: the interpreter may install them later
        // (`install_python_calls`), and it is used only when one is made.
        // A library reads no model catalog of its own, so its own file is the
        // `corvid.toml` its build carried beside it.
        let beside_library = crate::library_folder::library_folder().map(|folder| folder.join("corvid.toml"));
        let own_file = self.model_catalog_file.as_deref().or(beside_library.as_deref());
        // A built program's runtime is given its own `corvid.toml` beside
        // the binary, and a library's is beside the library; that folder is
        // where a bundled Python is opened from.
        let built_program = own_file.and_then(std::path::Path::parent);
        let python_library = crate::python_library::declared_in(
            crate::python_library::config_file(configured_catalog_file(), own_file, self.model_catalog_root.as_deref()).as_deref(),
            built_program,
        );
        // Where the configuration lives is named, never discovered from the
        // working directory (config location CL-1): `CORVID_CONFIG` names a
        // file that must exist; otherwise the runner's own file or root.
        let model_catalog_error = if model_catalog.is_empty() {
            let loaded = match (configured_catalog_file(), self.model_catalog_file, self.model_catalog_root) {
                (Some(file), _, _) if !file.is_file() => Err(RuntimeError::ModelCatalogParse {
                    path: file.clone(),
                    message: "CORVID_CONFIG names this file, which does not exist".to_string(),
                }),
                (Some(file), _, _) => ModelCatalog::load_from_path(&file),
                (None, Some(file), _) if file.is_file() => ModelCatalog::load_from_path(&file),
                (None, Some(_), _) => Ok(None),
                (None, None, Some(root)) => ModelCatalog::load_walking(&root),
                (None, None, None) => Ok(None),
            };
            match loaded {
                Ok(Some(loaded)) => {
                    model_catalog.extend(loaded);
                    None
                }
                Ok(None) => None,
                Err(err) => Some(err),
            }
        } else {
            None
        };
        let tracer = self.tracer.unwrap_or_else(Tracer::null);
        let recorder = Recorder::for_tracer(&tracer, self.trace_schema_writer)
            .map(|recorder| Arc::new(recorder.with_source_path(self.trace_source.clone())));
        let (mode, replay_error, rollout_seed) = if let Some(path) = self.replay_trace {
            let replay_load = if let Some((step_1based, replacement)) = self.replay_mutation {
                ReplaySource::from_path_with_mutation(path, step_1based, replacement)
            } else if let Some(model) = self.replay_model_swap {
                ReplaySource::from_path_with_model(path, model)
            } else {
                ReplaySource::from_path(path)
            };
            match replay_load {
                Ok(source) => (
                    RuntimeMode::Replay(source.clone()),
                    None,
                    source.initial_rollout_seed(),
                ),
                Err(err) => (
                    RuntimeMode::Live,
                    Some(err),
                    self.rollout_seed.unwrap_or_else(crate::tracing::now_ms),
                ),
            }
        } else {
            (
                RuntimeMode::Live,
                None,
                self.rollout_seed.unwrap_or_else(crate::tracing::now_ms),
            )
        };
        if let Some(recorder) = &recorder {
            recorder.emit_schema_header();
            recorder.emit_seed_read("rollout_default_seed", rollout_seed);
        }
        // Slices 35V2-P38-C-4 / C-5: quarantine every side-effect
        // surface when entering a Substitute-mode replay (the default
        // for `corvid replay` and `corvid jobs replay`). Differential
        // mode keeps live adapters / clients — its whole purpose is
        // to compare recorded output against live calls. Mutation
        // mode also keeps live access because the mutation produces
        // a counterfactual that may legitimately reach the registry.
        //
        // Surfaces:
        // - C-4: `LlmRegistry::quarantine_all` wraps every adapter
        //   so direct registry calls refuse with `QuarantineViolation`.
        // - C-5 HTTP: `HttpClient::quarantine` flag short-circuits
        //   `send`. Connector / tool HTTP calls during replay are
        //   blocked.
        // - C-5 Store: `StoreManager::quarantine_writes` short-
        //   circuits `put` / `put_record` / `put_record_if_revision`
        //   / `delete` / `delete_with_policy`. Reads pass through.
        //   The durable job queue uses raw `rusqlite` and is
        //   unaffected.
        // - C-5 IO: `IoRuntime::quarantine_writes` short-circuits
        //   `write_text*`. Reads pass through. Trace emission uses
        //   `JsonlTraceWriter` directly and is unaffected.
        let mut llms = self.llms;
        // Every client the runtime makes trusts the authorities `[http]
        // trust` names, however the builder was put together: the model
        // providers registered before `http_trust` was given, the
        // embedder, and the MCP servers over HTTP. A client a test gives
        // with `http_client` is its own. With no authority named, each was
        // made with the built-in roots already, so none is made again.
        let mut rag_embedder = self.rag_embedder;
        let mut mcp = self.mcp;
        if !self.http_trust.is_built_in_only() {
            llms.trust_all(&self.http_trust);
            rag_embedder = rag_embedder.map(|embedder| embedder.trusting(&self.http_trust).unwrap_or(embedder));
            mcp = mcp.trusting(&self.http_trust);
        }
        // Every client, including a test's override, checks redirect
        // destinations against the same egress policy as first requests.
        let mut http = self.http_client_override.unwrap_or_else(|| HttpClient::trusting(&self.http_trust));
        http.set_egress_policy(self.http_policy.clone());
        let mut stores = self.stores;
        let mut io = IoRuntime::new();
        let db_registry = DbHandleRegistry::new();
        if let RuntimeMode::Replay(source) = &mode {
            if !source.uses_live_llm() {
                llms.quarantine_all();
                http.quarantine();
                stores.quarantine_writes();
                io.quarantine_writes();
                // Slice 33S3b — flip the SQLite write-quarantine.
                // `Runtime::db_execute_tool` then refuses with
                // `QuarantineViolation { surface: "db", .. }`.
                // Reads (`db_query_tool`) pass through; the
                // dispatch-level substitution path is the upper
                // gate (33S3c integrates the trace-substitution
                // layer alongside the io / http precedents).
                db_registry.quarantine_writes();
            }
        }
        Runtime {
            fallback_notices_held_for_tests: false,
            protocol_invocations: Default::default(),
            embedding_models: Default::default(),
            transcription_models: Default::default(),
            speech_models: Default::default(),
            image_models: Default::default(),
            checked_embedding_tables: Default::default(),
            checked_numbered_tables: Default::default(),
            tools: self.tools,
            llms,
            approver: self
                .approver
                .unwrap_or_else(|| Arc::new(StdinApprover::new())),
            human: self
                .human
                .unwrap_or_else(|| Arc::new(StdinHumanInteractor::new())),
            tracer,
            recorder,
            mode,
            replay_error,
            default_model: self.default_model,
            model_catalog,
            model_catalog_error,
            run_progress: None,
            request_stop: None,
            change_log: None,
            declared_prices: Default::default(),
            declared_routing: Default::default(),
            rollout_state: Arc::new(AtomicU64::new(rollout_seed)),
            calibration: CalibrationStore::default(),
            prompt_cache: PromptCache::default(),
            stores,
            usage_ledger: LlmUsageLedger::new(),
            run_usage: None,
            caller_tokens: self.caller_tokens,
            data_keys: crate::data_keys::DataKeys::default(),
            http,
            http_policy: self.http_policy,
            http_trust: self.http_trust,
            io,
            io_policy: self.io_policy,
            rag_embedder,
            mcp,
            db_registry,
            table_databases: crate::tables::TableDatabases::default(),
            secrets: SecretRuntime::new(),
            cache: std::sync::Arc::new(std::sync::Mutex::new(
                crate::cache::CacheRuntime::new(),
            )),
            queue: QueueRuntime::new(),
            connector_mode: self.connector_mode,
            connector_calls: std::sync::Arc::new(self.connector_calls),
            python_calls: std::sync::Arc::new(std::sync::RwLock::new(self.python_calls)),
            python_library,
            connector_rate_state: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            // Slice 52h-2: bound by the job executor via
            // `Runtime::with_durable_job`, never at build time — an
            // ordinary run has no durable job, which is exactly what
            // makes protocol execution refuse outside one.
            durable_job: None,
            // Bound by a worker for the job it runs
            // (`Runtime::with_job_lease`), never at build time.
            job_lease: None,
            // Bound by a server for a request that can wait for approval
            // (`Runtime::with_held_record`), never at build time.
            held_record: None,
            // A slow subscriber that falls this far behind is told it
            // lagged and takes a fresh snapshot (B14).
            table_commits: tokio::sync::broadcast::channel(1024).0,
            instance_id: crate::tables::new_instance_id(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn mock_tool_responses_are_registered_and_consumed_fifo() {
        let mut map = serde_json::Map::new();
        map.insert("lookup".to_string(), json!(["first", "second"]));

        let mut builder = Runtime::builder();
        builder.register_mock_tool_responses(map);
        let runtime = builder.build();

        let first = runtime.tools().call("lookup", vec![]).await.unwrap();
        let second = runtime.tools().call("lookup", vec![]).await.unwrap();
        assert_eq!(first, json!("first"));
        assert_eq!(second, json!("second"));
    }

    #[tokio::test]
    async fn mock_tool_response_queue_exhaustion_is_explicit() {
        let mut map = serde_json::Map::new();
        map.insert("lookup".to_string(), json!("only"));

        let mut builder = Runtime::builder();
        builder.register_mock_tool_responses(map);
        let runtime = builder.build();

        runtime.tools().call("lookup", vec![]).await.unwrap();
        let err = runtime.tools().call("lookup", vec![]).await.unwrap_err();
        assert!(matches!(
            err,
            RuntimeError::ToolFailed { ref tool, ref message }
                if tool == "lookup" && message.contains("response queue exhausted")
        ));
    }
}

/// The configuration file `CORVID_CONFIG` names, when it names one.
fn configured_catalog_file() -> Option<PathBuf> {
    std::env::var_os("CORVID_CONFIG").filter(|value| !value.is_empty()).map(PathBuf::from)
}
