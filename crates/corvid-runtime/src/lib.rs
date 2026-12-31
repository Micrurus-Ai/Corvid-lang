//! Corvid native runtime.
//!
//! Provides the support library both backends (interpreter + future
//! Cranelift codegen) call into:
//!
//! * **Tool dispatch** via `ToolRegistry` — async handlers keyed by name.
//! * **Approval flow** via the `Approver` trait — stdin or programmatic.
//! * **LLM adapters** via `LlmRegistry` — model-prefix dispatch over a
//!   trait-object adapter list, including the mock adapter used by tests
//!   and offline demos.
//! * **Tracing** via `Tracer` — JSONL events to disk, swallowing IO
//!   errors so a broken trace cannot crash an agent.
//!
//! The boundary is JSON: handlers and adapters take and return
//! `serde_json::Value`. The interpreter converts to and from its own
//! `Value` type at the call boundary. This keeps `corvid-runtime`
//! independent of `corvid-vm` and matches the wire format every real
//! tool / LLM uses.
//!
//! See `ARCHITECTURE.md` §6.

// The native async runtime introduces a C-ABI bridge module
// (`ffi_bridge`) that compiled Corvid binaries call into. That module must
// use `unsafe` to handle raw pointers across the FFI boundary — it's the
// only place in the crate where unsafe is allowed. Every other module
// must stay unsafe-free; the file-level `#![deny(unsafe_code)]` enforces
// that, and `ffi_bridge` opts in explicitly with a module-level allow
// alongside a written rationale.
#![deny(unsafe_code)]

// First, so every module below can write to the log with `say!`.
#[macro_use]
pub mod log_line;
pub mod arithmetic_error;
pub mod abi;
// The status a returned error is answered with lives beside the contract,
// which publishes it; every server answers from the same function.
pub use corvid_abi::action_status;
pub mod activity;
pub mod activity_feed;
pub mod browser_answers;
pub mod browser_forms;
pub mod list_order;
pub mod merge_order;
pub mod list_size;
pub mod missing_map_key;
pub mod number_methods;
pub mod moved_on;
pub mod page_answer;
pub mod page_forms;
pub mod asset_cache;
#[cfg(test)]
mod asset_cache_tests;
/// The text of [`asset_cache`], which `corvid build` writes into the server
/// it generates, so both servers answer a fixed file by one rule.
pub const ASSET_CACHE_SOURCE: &str = include_str!("asset_cache.rs");
pub mod answer_headers;
#[cfg(test)]
mod answer_headers_tests;
/// The text of [`answer_headers`], which `corvid build` writes into the
/// server it generates, so both servers decide an answer's headers by one
/// rule.
pub const ANSWER_HEADERS_SOURCE: &str = include_str!("answer_headers.rs");
/// The text of `corvid_text::library_error`, which `corvid build` writes
/// into the server it generates: its own log lines, and what it passes on
/// from its runners, have the password of every address replaced by the
/// rule this runtime's log follows.
pub const LIBRARY_ERROR_SOURCE: &str = corvid_text::LIBRARY_ERROR_SOURCE;
/// The text of `corvid_text::secret_names`, which `corvid build` writes
/// into the server it generates: its own log lines hide the value of every
/// variable named like a secret, by the rule this runtime's log follows.
pub const SECRET_NAMES_SOURCE: &str = corvid_text::SECRET_NAMES_SOURCE;
/// The text of `corvid_text::address_credentials` and of the decoder it
/// reads, which `corvid build` writes into the server it generates: its
/// own log lines hide the password of an address in its environment, and
/// the value of each query parameter named like a secret, by the rule
/// `known_secrets::note_address` follows.
pub const ADDRESS_CREDENTIALS_SOURCE: &str = corvid_text::ADDRESS_CREDENTIALS_SOURCE;
pub const URL_COMPONENT_SOURCE: &str = corvid_text::URL_COMPONENT_SOURCE;
pub mod asset_tag;
pub mod page_icon;
pub mod page_stream;
/// The files a web project serves from its `assets/` folder, read by both
/// servers.
pub mod web_assets;
pub mod page_look;
pub mod row_not_shown;
pub mod page_language;
pub mod page_part;
pub mod page_scripts;
pub(crate) mod page_tags;
pub mod readable_label;
pub mod refused_form;
pub mod row_buttons;
pub mod adversarial;
pub mod conversation;
pub mod prompt_stream;
pub mod prompt_functions;
mod prompt_repair;
pub use prompt_repair::{prompt_repair_feedback, prompt_repair_rendered, RefusedBy};
pub mod route_stream_events;
pub mod public_failure_text;
pub mod route_policy;
pub mod webhook_route;
pub mod route_path;
#[cfg(test)]
mod route_path_tests;
/// The text of [`route_path`], which `corvid build` writes into the server
/// it generates, so a built server decides which route a path reaches by
/// the same code as `corvid serve`.
pub const ROUTE_PATH_SOURCE: &str = include_str!("route_path.rs");
pub mod readiness;
pub mod command_line_arguments;
pub mod sign_in;
pub mod judged_guard;
pub mod approval_answers;
pub mod approval_authorization;
pub mod approval_reviewer;
pub mod held_record;
pub mod held_requests;
pub mod queue_approver;
pub mod approval_policy;
pub mod approval_queue;
pub mod approval_call;
pub mod approval_pages;
pub mod data_dir;
pub mod request_limit;
pub mod request_stop;
pub mod retired_settings;
pub mod test_switches;
/// The text of [`test_switches`], which `corvid build` writes into the
/// server it generates: a built server decides which test switches it
/// honours, and refuses the rest, by this one list.
pub const TEST_SWITCHES_SOURCE: &str = include_str!("test_switches.rs");
pub mod delegation_grants;
pub mod kept_state_line;
pub mod model_answers_line;
pub mod approval_ui;
pub mod approvals;
pub mod assistant_answers;
pub mod assistant_confirmations;
pub mod approver_bridge;
pub(crate) mod attestation_store;
pub mod auth;
pub mod calibration;
pub mod cache;
pub mod capability_contract;
pub mod catalog;
pub mod change_log;
pub mod catalog_c_api;
pub mod citation;
pub mod connectors;
pub mod number_text;
pub mod shown_text;
pub mod source_position;
pub mod db;
pub mod protocol;
pub mod protocol_simulate;
pub mod effect_filter;
pub mod embedding_column;
pub mod ensemble;
pub mod env;
/// Re-export shim. `RuntimeError` and the `errors` module moved to
/// `corvid-runtime-core` in slice 33J7b-3d so wasm-clean callers
/// can surface the same error vocabulary as native CLI users. The
/// `crate::errors::RuntimeError` path keeps resolving for every
/// internal call site.
pub mod errors {
    pub use corvid_runtime_core::errors::*;
}
pub mod call_depth;
pub mod ffi_bridge;
pub mod grounded_handles;
pub mod human;
pub mod http;
pub(crate) mod http_redact;
pub mod http_trust;
pub mod http_events;
pub mod browser;
pub mod io;
pub mod json;
pub mod jwt_verify;
pub mod lineage;
pub mod lineage_drift;
pub mod lineage_eval;
pub mod lineage_incidents;
pub mod lineage_redact;
pub mod lineage_render;
pub mod lineage_trace;
pub mod refused_request;
pub mod budget;
pub mod parallel_events;
pub mod parallel_group;
pub mod run_progress;
pub mod run_receipts;
pub mod sqlite_schema;
pub mod sqlite_writes;
pub mod streamed_result;
pub mod kept_answer;
pub mod agent_frames;
pub mod caller_tokens;
pub mod data_keys;
pub mod answered_calls;
pub mod held_upload;
pub mod kept_uploads;
pub mod known_secrets;
pub mod upload_reading;
pub mod process_end;
/// The text of [`process_end`], which `corvid build` writes into the server
/// it generates, so a built server says how a stopped handler ended in the
/// words `corvid run` uses.
pub const PROCESS_END_SOURCE: &str = include_str!("process_end.rs");
pub mod process_lock;
/// The text of [`process_lock`], which `corvid build` writes into the
/// server it generates, so a built server holds its start by the runtime's
/// own lock rule.
pub const PROCESS_LOCK_SOURCE: &str = include_str!("process_lock.rs");
pub mod approval_decider;
pub mod approval_decision;
pub mod request_id;
pub mod request_run;
pub mod approval_decisions;
pub mod approval_activity;
pub mod granted_approval;
pub mod approved_results;
pub mod private_dir;
pub mod private_file;
#[cfg(windows)]
pub(crate) mod private_windows;
pub mod llm;
pub mod model_declarations;
pub mod models;
pub mod native_layout;
mod native_trace;
pub mod observation_handles;
pub mod live_process;
mod live_process_draw;
/// The text of [`live_process`], which `corvid build` writes into the
/// server it generates beside [`PROCESS_LOCK_SOURCE`]: the built server
/// takes its start's lock by the code `corvid serve` takes its own by.
pub const LIVE_PROCESS_SOURCE: &str = include_str!("live_process.rs");
pub mod live_socket;
pub mod observe;
pub mod ops_show;
pub mod otel_export;
/// Slice 40J: SDK-backed OTLP exporter alongside the hand-rolled
/// `otel_export` path. Production callers flow through the SDK
/// (batched, retry-aware, semantic-convention-correct);
/// `otel_export` remains for compatibility tests.
pub mod otel_sdk_export;
pub mod otel_schema;
pub mod prompt_cache;
/// Re-export shim. The provenance types moved to `corvid-runtime-core`
/// in slice 33J7b-3a so the wasm-clean playground can mint and verify
/// `GroundedValue`s without pulling the native runtime's tokio /
/// reqwest / postgres surface. Native consumers see no change:
/// `corvid_runtime::provenance::GroundedValue` continues to resolve.
pub mod provenance {
    pub use corvid_runtime_core::provenance::*;
}
mod imported_python;
pub use imported_python::PythonReturns;
pub mod python_calls;
pub mod library_error;
mod library_folder;
mod python_library;
pub mod python_bundle;
#[cfg(feature = "python")]
mod python_start_check;
#[cfg(feature = "python")]
pub mod python_ffi;
#[cfg(feature = "python")]
pub mod python_tools;
// Loading a shared library and calling across its C boundary is unsafe;
// it is confined to this one module.
#[cfg(feature = "python")]
#[allow(unsafe_code)]
pub mod python_plugin;
pub mod python_host;
pub mod queue;
pub mod mcp;
pub mod rag;
/// Slice 38K: multi-worker durable-queue runner over `queue`.
pub mod job_arguments;
pub mod held_lease;
pub mod worker_pool;
pub mod record;
pub mod refused_deliveries;
pub mod redact;
pub mod server_stop;
pub mod stopped_program;
pub mod replay;
pub mod replay_dispatch;
pub mod review_queue;
pub mod runtime;
pub mod tables;
pub mod secret_arguments;
pub mod secrets;
pub mod string;
pub mod store;
pub mod test_from_traces;
pub mod tools;
pub mod run_export;
pub mod trace_directory;
pub mod trace_switch;
pub mod tracing;
pub mod unanswered_calls;
pub mod usage;

// Re-exports consumed by `corvid-macros`-expanded code. The proc-macro
// emits `::corvid_runtime::inventory::submit! { ... }` and
// `::corvid_runtime::ToolMetadata { ... }`; users never write these
// paths by hand.
pub use abi::{
    registered_tool_count, CorvidGroundedBoolReturn, CorvidGroundedFloatReturn,
    CorvidGroundedHandle, CorvidGroundedIntReturn, CorvidGroundedStringReturn,
    CorvidObservationHandle, CorvidString, CorvidToolJsonFn, ToolMetadata,
    CORVID_NULL_GROUNDED_HANDLE, CORVID_NULL_OBSERVATION_HANDLE,
};
pub use inventory;
// Re-exported so the `#[tool]` macro's generated JSON-dispatch wrapper
// can marshal args/results without the user crate adding a serde_json
// dependency of its own.
pub use serde_json;
// Re-exported so a `#[tool]` that takes a `Secret` receives one, built
// from the revealed text without a copy, which wipes itself on drop.
pub use corvid_crypto;

/// C runtime source fingerprint. Used by the native-tier compile
/// cache (`corvid-driver::native_cache`) to invalidate cached
/// Corvid binaries when any of the C support files change.
///
/// The previous formulation read the compiled staticlib's bytes
/// off disk via a `C_RUNTIME_LIB_PATH` constant that the build
/// script wrote with the absolute `OUT_DIR` path embedded in it.
/// That absolute path broke bit-identical rebuilds — two builds
/// with different `CARGO_TARGET_DIR` values produced two
/// different embedded paths, even with `--remap-path-prefix`
/// applied to rustc (the remap doesn't touch string literals in
/// build-script-generated source). Embedding the C source bytes
/// directly through `include_bytes!` covers the same
/// invalidation property — any edit to alloc.c / strings.c /
/// etc. changes the fingerprint and busts the cache — while
/// staying deterministic across host paths.
///
/// The not-covered axes (host toolchain version, libc version)
/// match the cache's existing documented escape hatch (`cargo
/// clean` or `rm -rf target/cache/native/`).
pub mod c_runtime {
    /// Source and header contents in build-input order, without host paths.
    pub const SOURCE_FILE_BYTES: &[&[u8]] =
        include!(concat!(env!("OUT_DIR"), "/native_runtime_inputs.rs"));
}

pub use adversarial::{contradiction_flag, trace_text};
pub use approvals::{
    ApprovalCard, ApprovalCardArgument, ApprovalDecision, ApprovalRequest, ApprovalRisk, Approver,
    ProgrammaticApprover, StdinApprover,
};
pub use approval_authorization::{
    authorize_approval_transition, ApprovalActorContext, ApprovalTransitionKind,
};
pub use approval_queue::{
    ApprovalAuditCoverage, ApprovalContractRecord, ApprovalCreate, ApprovalQueueAuditEvent,
    ApprovalQueueRecord, ApprovalQueueRuntime,
};
pub use approval_policy::{
    validate_approval_contract_policy, validate_approval_contract_policy_at,
    ApprovalContractPolicyReport,
};
pub use approval_ui::{
    approval_ui_payload, check_approval_ui_contract, ApprovalUiAuditEvent, ApprovalUiContractCheck,
    ApprovalUiPayload, ApprovalUiTarget,
};
pub use auth::{
    authorize_trace_permission, hash_api_key_secret, hash_oauth_state, hash_session_secret,
    validate_jwt_verification_contract, verify_api_key_secret, ApiKeyCreate, ApiKeyRecord,
    ApiKeyResolution, AuthActor, AuthAuditEvent, AuthTraceContext, AuthorizationDecision,
    authorize_route, effective_permissions_for, mint_csrf_token, verify_csrf_double_submit,
    CsrfError, CsrfRequestMethod, hash_delegation_secret, DelegatedAction, DelegationCreate,
    DelegationMode, DelegationRecord,
    ExternalIdentityLink, FirstLoginPolicy, Invitation, InvitationCreate, JwtContractDiagnostic,
    JwtVerificationContract, OAuthCallbackResolution, OAuthStateCreate, OAuthStatePurpose,
    OAuthStateRecord, PermissionRequirement, ProvisioningOutcome, ProvisioningRequest,
    RouteAuthzOutcome, RoutePolicyRequirement, SessionAuthRuntime, SessionCreate, SessionRecord,
    SessionResolution, SessionState, TenantSource,
};
pub use calibration::{CalibrationObservation, CalibrationStats};
pub use cache::{
    build_cache_key, cache_entry_metadata, CacheEntry, CacheEntryMetadata, CacheKey,
    CacheKeyInput, CacheRuntime,
};
pub use capability_contract::{
    CapabilityCheckKind, CapabilityCheckStatus, CapabilityContractCheck, CapabilityContractOptions,
    CapabilityContractReport,
};
pub use catalog::{
    call_agent as catalog_call_agent, descriptor_hash as catalog_descriptor_hash,
    descriptor_json as catalog_descriptor_json, find_agents_where as catalog_find_agents_where,
    list_agents as catalog_list_agents, pre_flight, CorvidAgentHandle, CorvidApprovalDecision,
    CorvidApprovalRequired, CorvidApproverFn, CorvidCallStatus, CorvidFindAgentsResult,
    CorvidPreFlight, CorvidPreFlightStatus, CorvidTrustTier,
};
pub use corvid_trace_schema::{TraceEvent, WRITER_INTERPRETER, WRITER_NATIVE};
pub use db::{
    decode_i64 as db_decode_i64, decode_string as db_decode_string, DbCell, DbDecodeError,
    DbExecuteResult, DbHandleInner, DbHandleRegistry, DbQueryRows, DbValue, PostgresDbRuntime,
    SqliteDbRuntime,
};
pub use effect_filter::CorvidFindAgentsStatus;
pub use ensemble::{ensemble_measure, majority_vote, weighted_vote, EnsembleMeasure, EnsembleVoteOutcome};
pub use env::{find_dotenv_walking, load_dotenv, load_dotenv_walking};
pub use corvid_runtime_core::errors::RuntimeError;
pub use http::{
    record_exchange, request_fingerprint, HttpClient, HttpEgressPolicy, HttpHeader, HttpRequest,
    HttpResponse, HttpRetryPolicy, RecordedHttpExchange,
};
pub use io::{
    DirectoryEntry, FileRead, FileSystemEffect, FileWrite, IoRuntime, IoToolPolicy, TextLineStream,
};
pub use lineage::{
    lineage_span_id, validate_lineage, LineageEvent, LineageKind, LineageStatus, LineageValidation,
    LINEAGE_SCHEMA,
};
pub use lineage_drift::{
    compute_lineage_drift_report, summarize_lineage_drift_metrics, LineageDriftReport,
    LineageDriftSummary,
};
pub use lineage_eval::{
    lineage_eval_fixture_hash, promote_lineage_events_to_eval, LineageEvalFixture,
    LineageEvalPromotionError, LINEAGE_EVAL_FIXTURE_SCHEMA,
};
pub use lineage_incidents::{
    group_lineage_incidents, LineageIncidentGroup, LineageIncidentGroupKind,
};
pub use lineage_redact::{
    lineage_redaction_policy_hash, redact_lineage_event, redact_lineage_events,
    LineageRedactionPolicy,
};
pub use lineage_render::render_lineage_tree;
pub use lineage_trace::{lineage_from_trace, ROUTE_REQUEST_EVENT};
pub use refused_request::{record_refused_request, REQUEST_REFUSED_EVENT};
pub use parallel_events::{PARALLEL_BRANCH_FINISHED, PARALLEL_BRANCH_STARTED, PARALLEL_OUTCOMES, PARALLEL_SCHEDULED};
pub use llm::{
    anthropic::AnthropicAdapter,
    gemini::GeminiAdapter,
    mock::{EnvVarMockAdapter, MockAdapter},
    ollama::OllamaAdapter,
    openai::OpenAiAdapter,
    openai_compat::OpenAiCompatibleAdapter,
    LlmAdapter, LlmRegistry, LlmRequest, LlmResponse, ProviderHealth, TokenUsage,
};
pub use models::{CallPrices, ModelCatalog, ModelSelection, PromptSize, RegisteredModel};
pub use observe::{
    approval_summary, latency_histogram, provider_observations, route_summaries,
    runtime_observation_summary, ApprovalObservationSummary, LatencyObservation,
    ProviderObservation, RouteObservationSummary, RuntimeObservationSummary,
};
pub use otel_export::{
    build_otel_export_batch, OtelExportBatch, OtelExportError, OtelExportReport,
    OtelExporterConfig, OtelHttpExporter,
};
pub use otel_schema::{
    lineage_to_otel_span, required_otel_metrics, OtelMetricMapping, OtelSpanMapping,
    OTEL_SCHEMA_VERSION,
};
pub use corvid_runtime_core::provenance::{
    GroundedValue, ProvenanceChain, ProvenanceEntry, ProvenanceKind,
};
pub use queue::{DurableQueueRuntime, QueueJob, QueueJobStatus, QueueRuntime};
pub use rag::{
    chunk_document, chunk_document_with_config, document_from_text, load_html, load_markdown,
    load_pdf, EmbedderConfig, EmbeddingVector, OllamaEmbedder, OpenAiEmbedder, RagChunk,
    RagChunkingConfig, RagDocument, RagEmbedder, RagEmbeddingRecord, RagSearchHit, RagSqliteIndex,
    OLLAMA_EMBEDDING_BASE, OPENAI_EMBEDDING_BASE,
};
pub use record::{Recorder, TRACE_RUN_ID_ENV, TRACE_SOURCE_ENV};
pub use redact::RedactionSet;
pub use stopped_program::{exit_status_text, stopped_program_output, StoppedProgramOutput};
pub use replay::{
    LlmDivergence, ModelDivergence, MutationDivergence, RecordedParallelArm, RecordedParallelOutcomes,
    ReplayDifferentialReport, ReplayDivergence, ReplayMutationReport, ReplaySource,
    RunCompletionDivergence, SubstitutionDivergence,
};
pub use review_queue::{
    create_review_record, resolve_review_record, review_lineage_event, review_reason_for_event,
    ReviewQueueError, ReviewQueuePolicy, ReviewQueueRecord, ReviewQueueRuntime, ReviewReason,
    ReviewStatus,
};
pub use runtime::{estimate_tokens, DEFAULT_COMPLETION_TOKEN_ESTIMATE, audio_media_type, image_media_type, media_answer_mismatch, MEDIA_RESPONSE_FORMAT, AudioInput, ImageModel, OpenAiPainter, OpenAiSpeaker, OpenAiTranscriber, Painter, Runtime, RuntimeBuilder, TokenizerInput, TokenizerOutput, Speaker, SpeechModel, Transcriber, TranscriptSegment, TranscriptStream, TranscriptionModel};
pub use secret_arguments::{wipe_json, RevealedToolArguments, CORVID_SECRET_SCRUBBED_KEY, DECODED_KEY_TO_TOOL, REDACTED_SECRET};
pub use secrets::{SecretAuditMetadata, SecretRead, SecretRuntime};
#[cfg(feature = "python")]
pub use python_ffi::{PythonRuntime, PythonSandboxProfile};
pub use store::{
    InMemoryStoreBackend, SqliteStoreBackend, StoreBackend, StoreKind, StoreManager,
    StorePolicySet, StoreRecord,
};
pub use test_from_traces::{
    run_test_from_traces, Divergence, FlakeRank, ModelSwapOutcome, PromoteDecision,
    PromotePromptMode, TestFromTracesOptions, TestFromTracesReport, TestFromTracesSummary,
    TraceHarnessMode, TraceHarnessRequest, TraceHarnessRun, TraceOutcome, Verdict,
};
pub use tools::{ToolHandler, ToolRegistry};
pub use tracing::{fresh_run_id, now_ms, Tracer};
pub use usage::{LlmUsageLedger, LlmUsageRecord, LlmUsageTotals};
