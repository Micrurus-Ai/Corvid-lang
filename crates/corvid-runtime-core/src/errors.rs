//! Runtime errors raised by Corvid's deterministic core.
//!
//! Distinct from `corvid-vm::InterpError` — those are interpreter-level
//! (type mismatch, division by zero). These cover the runtime boundary:
//! tool dispatch, approval flow, LLM adapters, tracing.
//!
//! The interpreter wraps `RuntimeError` into `InterpError::Runtime(...)`
//! when it bubbles up to user code; downstream renderers can pattern-match
//! either form.
//!
//! Lives in `corvid-runtime-core` so wasm-clean callers (the browser
//! playground, future agent-execution paths) can surface the same
//! error vocabulary as native CLI users. `corvid-runtime` re-exports
//! through its `errors` module so existing native consumers see no API
//! change.

use crate::replay_divergence::ReplayDivergence;
use corvid_trace_schema::FailureKind;
use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum RuntimeError {
    /// A tool name was called that has no registered handler.
    UnknownTool(String),

    /// A tool handler returned an error.
    ToolFailed { tool: String, message: String },

    /// A tool answered with something its declared type cannot hold, found
    /// before the answer was recorded because the type can hold a `Secret`.
    /// `problem` names the tool and the place, never the answer's text.
    ToolReplyUnusable { tool: String, problem: String },

    /// A call did not finish before the deadline of the `try ... timeout`
    /// around it (native code, recoverable failures TE-3e). An outage, as
    /// the interpreter's timeout is.
    TimedOut { milliseconds: u64 },

    /// A prompt name was called that has no registered template / handler.
    UnknownPrompt(String),

    /// No LLM adapter is registered that can handle the requested model.
    NoAdapter(String),

    /// A known provider serves the model, but its key is not set.
    ModelKeyMissing { model: String, provider: String, key_vars: Vec<String> },

    /// A call under a `@budget` to a model whose provider bills per token,
    /// with no price, refused before it is sent: its cost would be unknown,
    /// so the budget could not hold it (model prices MP-2). `price_fields`
    /// names the fields that price it.
    UnpricedModelUnderBudget { model: String, provider: String, price_fields: Vec<String> },

    /// An LLM adapter returned an error (HTTP, parse, etc.).
    AdapterFailed { adapter: String, message: String },

    /// The program calls Python, and Python (or the Corvid Python plugin)
    /// cannot be loaded here; `reason` says what to install. A refusal,
    /// not an outage: retrying cannot help.
    PythonUnavailable { reason: String },

    /// A Python FFI import/call failed.
    PythonFailed {
        module: String,
        function: String,
        traceback: String,
    },

    /// A Python FFI call requested a host capability not declared by policy.
    PythonPolicyDenied {
        module: String,
        function: String,
        required_effect: String,
    },

    /// Approval was denied (user said no, programmatic approver returned deny).
    ApprovalDenied { action: String },

    /// Approval flow returned no synchronous decision — the approver
    /// queued the request for later out-of-band review and the agent
    /// must not proceed in this run. The `approval_id` is the queued
    /// item's identifier; callers route on it (e.g. `corvid serve`
    /// answers HTTP 202 carrying this id so the client can poll
    /// `/__approvals/<id>` for the eventual decision). Distinct from
    /// `ApprovalDenied` because there is no decision yet — a future
    /// reviewer or queue runtime decides; that decision lives in the
    /// approval queue store rather than in this RuntimeError.
    ApprovalQueued { approval_id: String },

    /// An approved request, run again from its start, reached a call
    /// before its last approved step that it did not make when it was
    /// asked: the program, or what the call would be given, changed
    /// (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
    /// The call is not made, so nothing done before the approval happens
    /// twice. A decision, never an outage, so nothing retries past it.
    WorkBeforeApprovalChanged { call: String },

    /// A durable job waits for something outside the program, such as a
    /// provider's batch (batch requests BR-2): not a failure, so the job
    /// is not retried as one. The worker releases it to run again at
    /// `until_ms`, when its journal serves every call it already made.
    JobWaiting { until_ms: u64, reason: String },

    /// A `with batch` prompt was called outside a durable job (batch
    /// requests BR-3): a batch answers within hours, and only a durable job
    /// can wait for it without holding a worker.
    BatchOutsideDurableJob { prompt: String },

    /// An `ask` or a `choose` was reached where no person can answer it: a
    /// durable job, which no one waits on, or a request `corvid serve`
    /// answers, whose caller is not at the server's terminal. Refused, and
    /// never read from a terminal nobody is at. `call` is the question as
    /// the program asked it; `reason` says why no one can answer and what
    /// to do instead. A decision, never an outage, so nothing retries it.
    NoPersonToAsk { call: String, reason: String },

    /// A `with batch` prompt's model is served by a provider with no batch
    /// API. Refused, never sent as an ordinary call at the ordinary price.
    BatchUnsupported { prompt: String, model: String, provider: String },

    /// The provider's batch finished without an answer to this call.
    BatchFailed { prompt: String, batch_id: String, reason: String },

    /// The provider certainly refused a batch submission (a client error such
    /// as a rate limit or a bad request), so nothing was submitted and the
    /// next run may submit again. A failure that leaves it unknown whether
    /// the batch exists is any other error.
    BatchNotSubmitted { provider: String, reason: String },

    /// Approval flow failed for a non-deny reason (timeout, IO).
    ApprovalFailed(String),

    /// Wire-format conversion failed (Value <-> JSON marshalling).
    Marshal(String),

    /// A store write was based on a stale record revision.
    StoreConflict {
        kind: String,
        store: String,
        key: String,
        expected_revision: u64,
        actual_revision: Option<u64>,
    },

    /// A store operation violated a declared store policy.
    StorePolicyViolation {
        kind: String,
        store: String,
        key: String,
        policy: String,
        message: String,
    },

    /// No model is configured for an LLM call. Hint to set `CORVID_MODEL`
    /// or pass `model=` per call.
    NoModelConfigured,

    /// The model catalog in `corvid.toml` was present but malformed.
    ModelCatalogParse { path: PathBuf, message: String },

    /// Capability-based routing could not find any registered model
    /// strong enough for the prompt's requirement.
    NoEligibleModel {
        required_capability: String,
        required_output_format: Option<String>,
        available_models: Vec<String>,
    },

    ModelOutputFormatMismatch {
        prompt: String,
        model: String,
        required_output_format: String,
        model_output_format: Option<String>,
    },

    /// A `route:` prompt evaluated every arm and found no match.
    NoMatchingRoute {
        prompt: String,
    },

    /// An adversarial pipeline's adjudicator returned a value that
    /// does not satisfy the runtime contradiction contract.
    InvalidAdversarialVerdict {
        prompt: String,
        message: String,
    },

    ReplayTraceLoad {
        path: PathBuf,
        message: String,
    },

    ReplayDivergence(ReplayDivergence),

    InvalidReplayMutation {
        step: usize,
        message: String,
    },

    /// A replay-mode runtime caught a side-effect call that bypassed the
    /// recorded-event substitution path. `surface` names the quarantined
    /// component (`"llm"` for slice `35V2-P38-C-4`; `"http"`, `"store"`,
    /// `"io"` follow in `35V2-P38-C-5`). `detail` carries human-readable
    /// context (adapter name, model, URL, file path) so the operator can
    /// trace the violation back to source. Surfaces this rather than
    /// `Other(...)` so the bypass case is testable and distinguishable
    /// from a `ReplayDivergence` (the substitution-mismatch case the
    /// interpreter path already produces today).
    QuarantineViolation {
        surface: String,
        detail: String,
    },

    /// Phase 33S0: an executing I/O surface (file / http / SQLite)
    /// was called before its per-surface slice (33S1 / 33S2 / 33S3)
    /// wired the actual runtime side. The ffi_bridge stubs return
    /// this variant so a program that tries to call e.g.
    /// `io.read_text(...)` against a partially-built toolchain gets
    /// a precise diagnostic naming the surface, not a generic crash.
    /// Cleared from existence by the per-surface slice landing the
    /// real implementation — once 33S1 ships, the `io` arm of any
    /// ffi_bridge function should never return this variant.
    SurfaceNotImplemented {
        surface: String,
        function: String,
    },

    /// A table or database operation failed: no connection, a missing
    /// table, a statement the database refused, a transaction it could
    /// not commit. A write conflict is not one; it is a value.
    DatabaseFailed { database: String, message: String },

    /// A local model file (B51) could not be loaded or run, or was given
    /// an input that does not fit its signature. Not an outage: the same
    /// file fails the same way for the same input, so a retry or a
    /// fallback cannot change it.
    LocalModelFailed { model: String, message: String },

    /// A local model file ran and answered with a number that is not
    /// finite (NaN or an infinity), which no `Float` in a program can
    /// hold. An unusable reply, as a remote model's reply that does not
    /// fit is: `try` can retry or catch it.
    LocalModelUnusable { model: String, message: String },

    /// A failure served from a replay trace. The trace keeps the text,
    /// the outage kind (none when it was not an outage) and the call that
    /// failed, so the same rule decides it in the replay as in the
    /// recorded run, and a fallback reads the same `Failure`.
    Recorded { message: String, kind: Option<FailureKind>, call: Option<String> },

    /// A project that answers from recorded answers was asked something
    /// nobody recorded. For that project the recordings are the model, so
    /// this is a model that could not answer: an outage `try ... else`
    /// catches (`docs/proposals/unrecorded-answer-is-a-model-failure.md`).
    /// `message` is what the author reads: the question and the line to
    /// paste.
    NoRecordedAnswer { prompt: String, message: String },

    /// The model answered, and its answer quotes nothing from the
    /// grounded input the prompt must cite (`cites ... strictly`). An
    /// answer the program cannot use is a model that could not answer:
    /// an outage `try ... else` catches and `try ... retry` asks again
    /// (`docs/proposals/a-failed-citation-check-can-be-caught.md`).
    AnswerNotCited { prompt: String },

    /// Catch-all. Prefer adding a dedicated variant.
    Other(String),
}

impl RuntimeError {
    /// Whether this failure is the outside world's: a tool, a model, a
    /// database or a provider that failed or answered unusably. Only an
    /// outage is retried by `try ... retry` or caught by `try ... else`.
    /// A bug (no such tool, no model configured, a refused policy) and a
    /// decision (a denied or queued approval, a replay divergence) are
    /// never outages, so neither can be retried or papered over.
    pub fn is_outage(&self) -> bool {
        self.outage_kind().is_some()
    }

    /// The call this failure names itself: the tool, the Python function
    /// or the database. A model adapter's failure names the provider, not
    /// the prompt, so it names no call; the interpreter names the prompt.
    pub fn failed_call(&self) -> Option<String> {
        match self {
            Self::ToolFailed { tool, .. } | Self::ToolReplyUnusable { tool, .. } => Some(tool.clone()),
            Self::PythonFailed { module, function, .. } => Some(format!("{module}.{function}")),
            Self::DatabaseFailed { database, .. } => Some(database.clone()),
            Self::Recorded { call, .. } => call.clone(),
            _ => None,
        }
    }

    /// What kind of outage this is, or `None` when it is not one. The one
    /// outage rule: [`Self::is_outage`] is this having a kind.
    pub fn outage_kind(&self) -> Option<FailureKind> {
        match self {
            Self::ToolFailed { .. } | Self::PythonFailed { .. } => Some(FailureKind::Tool),
            Self::TimedOut { .. } => Some(FailureKind::Timeout),
            Self::AdapterFailed { .. } | Self::NoRecordedAnswer { .. } | Self::AnswerNotCited { .. } => Some(FailureKind::Model),
            Self::DatabaseFailed { .. } => Some(FailureKind::Database),
            Self::LocalModelUnusable { .. } | Self::ToolReplyUnusable { .. } => Some(FailureKind::Unusable),
            Self::Recorded { kind, .. } => *kind,
            Self::UnknownTool(_)
            | Self::UnknownPrompt(_)
            | Self::NoAdapter(_)
            | Self::ModelKeyMissing { .. }
            | Self::UnpricedModelUnderBudget { .. }
            | Self::PythonUnavailable { .. }
            | Self::PythonPolicyDenied { .. }
            | Self::ApprovalDenied { .. }
            | Self::ApprovalQueued { .. }
            | Self::WorkBeforeApprovalChanged { .. }
            | Self::JobWaiting { .. }
            | Self::BatchOutsideDurableJob { .. }
            | Self::NoPersonToAsk { .. }
            | Self::BatchUnsupported { .. }
            | Self::BatchFailed { .. }
            | Self::BatchNotSubmitted { .. }
            | Self::ApprovalFailed(_)
            | Self::Marshal(_)
            | Self::StoreConflict { .. }
            | Self::StorePolicyViolation { .. }
            | Self::NoModelConfigured
            | Self::ModelCatalogParse { .. }
            | Self::NoEligibleModel { .. }
            | Self::ModelOutputFormatMismatch { .. }
            | Self::NoMatchingRoute { .. }
            | Self::InvalidAdversarialVerdict { .. }
            | Self::ReplayTraceLoad { .. }
            | Self::ReplayDivergence(_)
            | Self::InvalidReplayMutation { .. }
            | Self::QuarantineViolation { .. }
            | Self::SurfaceNotImplemented { .. }
            | Self::LocalModelFailed { .. }
            | Self::Other(_) => None,
        }
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTool(name) => write!(f, "no handler registered for tool `{name}`"),
            Self::ToolFailed { tool, message } => {
                write!(f, "tool `{tool}` failed: {message}")
            }
            Self::ToolReplyUnusable { problem, .. } => write!(f, "unusable reply: {problem}"),
            Self::TimedOut { milliseconds } => write!(f, "timed out after {milliseconds}ms"),
            Self::UnknownPrompt(name) => write!(f, "no prompt named `{name}`"),
            Self::NoAdapter(model) => {
                write!(
                    f,
                    "no LLM adapter registered for model `{model}`; a declared model reaches a provider when it says \
                     which one and the provider's id for it, as `provider: openai` and `name: \"gpt-4o-mini\"`"
                )
            }
            Self::ModelKeyMissing { model, provider, key_vars } => {
                let keys = key_vars.iter().map(|var| format!("`{var}`")).collect::<Vec<_>>().join(" or ");
                write!(
                    f,
                    "model `{model}` is served by {provider}, which needs {keys} set. Set it, or answer \
                     model calls from the project's recorded answers (`[models] answers = \"recorded\"`)"
                )
            }
            Self::UnpricedModelUnderBudget { model, provider, price_fields } => {
                let fields = price_fields.iter().map(|field| format!("`{field}`")).collect::<Vec<_>>().join(" and ");
                write!(
                    f,
                    "model `{model}` is served by {provider}, which bills per token, and has no price, so a `@budget` \
                     around this call could not hold it; the call was not sent. Give `{model}` its price per million \
                     tokens, {fields}, on its `model` declaration or in `corvid.toml` under `[llm.models.{model}]`"
                )
            }
            Self::AdapterFailed { adapter, message } => {
                write!(f, "LLM adapter `{adapter}` failed: {message}")
            }
            Self::PythonUnavailable { reason } => f.write_str(reason),
            Self::PythonFailed {
                module,
                function,
                traceback,
            } => {
                write!(f, "python call `{module}.{function}` failed: {traceback}")
            }
            Self::PythonPolicyDenied {
                module,
                function,
                required_effect,
            } => write!(
                f,
                "python call `{module}.{function}` requires undeclared effect `{required_effect}`"
            ),
            Self::ApprovalDenied { action } => {
                write!(f, "approval denied for `{action}`")
            }
            Self::ApprovalQueued { approval_id } => {
                write!(f, "approval queued for review (id `{approval_id}`)")
            }
            Self::WorkBeforeApprovalChanged { call } => write!(
                f,
                "before its last approved step, this request now calls {call} differently from when it was asked, so the call is not made a second time"
            ),
            Self::JobWaiting { reason, .. } => write!(f, "the job is waiting: {reason}"),
            Self::BatchOutsideDurableJob { prompt } => write!(
                f,
                "the prompt `{prompt}` is sent `with batch`, which answers within hours, so it runs only in a durable job: enqueue the agent with `corvid jobs enqueue`, or remove `with batch`"
            ),
            Self::NoPersonToAsk { call, reason } => write!(f, "nobody can answer `{call}`: {reason}"),
            Self::BatchUnsupported { prompt, model, provider } => write!(
                f,
                "the prompt `{prompt}` is sent `with batch`, but `{model}` is served by `{provider}`, which has no batch API here: route it to a provider with one (OpenAI, Anthropic), or remove `with batch`"
            ),
            Self::BatchNotSubmitted { provider, reason } => write!(f, "`{provider}` refused the batch, so nothing was submitted: {reason}"),
            Self::BatchFailed { prompt, batch_id, reason } => {
                write!(f, "the provider's batch `{batch_id}` for the prompt `{prompt}` finished without an answer: {reason}")
            }
            Self::ApprovalFailed(msg) => write!(f, "approval flow failed: {msg}"),
            Self::Marshal(msg) => write!(f, "value marshalling failed: {msg}"),
            Self::StoreConflict {
                kind,
                store,
                key,
                expected_revision,
                actual_revision,
            } => write!(
                f,
                "store conflict for {kind} `{store}` key `{key}`: expected revision {expected_revision}, found {}",
                actual_revision
                    .map(|revision| revision.to_string())
                    .unwrap_or_else(|| "missing record".to_string())
            ),
            Self::StorePolicyViolation {
                kind,
                store,
                key,
                policy,
                message,
            } => write!(
                f,
                "store policy `{policy}` rejected {kind} `{store}` key `{key}`: {message}"
            ),
            Self::NoModelConfigured => write!(
                f,
                "no model is named, so there is none to ask. Set CORVID_MODEL to a model of the provider whose key you set (ANTHROPIC_API_KEY, OPENAI_API_KEY or GEMINI_API_KEY), add `default_model = \"...\"` to corvid.toml, or pass `model=` per call. A key alone does not choose a model: which model answers, and at what price, is yours to say. To run with no model at all, answer from the recorded answers in `answers/`: for `corvid run`, `corvid serve` and `corvid test`, set CORVID_ANSWERS=recorded, or `answers = \"recorded\"` under `[models]` in corvid.toml; a program or server built with `corvid build` reads them when CORVID_RECORDED_ANSWERS_DIR names that directory."
            ),
            Self::ModelCatalogParse { path, message } => write!(
                f,
                "failed to parse model catalog in `{}`: {message}",
                path.display()
            ),
            Self::NoEligibleModel {
                required_capability,
                required_output_format,
                available_models,
            } => write!(
                f,
                "no eligible model for capability `{required_capability}`{}; available models: {}",
                required_output_format
                    .as_deref()
                    .map(|format| format!(" and output format `{format}`"))
                    .unwrap_or_default(),
                if available_models.is_empty() {
                    "none".to_string()
                } else {
                    available_models.join(", ")
                }
            ),
            Self::ModelOutputFormatMismatch {
                prompt,
                model,
                required_output_format,
                model_output_format,
            } => write!(
                f,
                "prompt `{prompt}` requires output format `{required_output_format}`, but model `{model}` advertises {}",
                model_output_format
                    .as_deref()
                    .map(|format| format!("`{format}`"))
                    .unwrap_or_else(|| "no output format".to_string())
            ),
            Self::NoMatchingRoute { prompt } => {
                write!(f, "no matching route arm for prompt `{prompt}`")
            }
            Self::InvalidAdversarialVerdict { prompt, message } => {
                write!(
                    f,
                    "invalid adversarial verdict for prompt `{prompt}`: {message}"
                )
            }
            Self::ReplayTraceLoad { path, message } => {
                write!(f, "failed to load replay trace `{}`: {message}", path.display())
            }
            Self::ReplayDivergence(err) => err.fmt(f),
            Self::InvalidReplayMutation { step, message } => write!(
                f,
                "invalid replay mutation at substitutable step {step}: {message}"
            ),
            Self::QuarantineViolation { surface, detail } => write!(
                f,
                "replay-mode quarantine ({surface}) blocked an unrecorded side-effect: {detail}"
            ),
            Self::SurfaceNotImplemented { surface, function } => write!(
                f,
                "`{function}` (`{surface}`) is declared but not built in this runtime yet, so calling it fails \
                 here; it does not quietly do nothing."
            ),
            Self::DatabaseFailed { database, message } => write!(f, "database `{database}`: {message}"),
            Self::LocalModelFailed { model, message } | Self::LocalModelUnusable { model, message } => {
                write!(f, "model `{model}`: {message}")
            }
            Self::Recorded { message, .. } => f.write_str(message),
            Self::NoRecordedAnswer { message, .. } => f.write_str(message),
            Self::AnswerNotCited { prompt } => write!(
                f,
                "citation verification failed for prompt `{prompt}`: response does not reference content from the cited context parameter"
            ),
            Self::Other(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for RuntimeError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slice 33S0 — the SurfaceNotImplemented variant renders a
    /// diagnostic that names both the surface and the function so
    /// an early caller (one reaching an ffi_bridge stub before
    /// 33S1/2/3 lands the real impl) sees a precise error rather
    /// than a generic "feature missing" sentinel.
    #[test]
    fn surface_not_implemented_display_names_surface_and_function() {
        let err = RuntimeError::SurfaceNotImplemented {
            surface: "io".to_string(),
            function: "io.read_text".to_string(),
        };
        let rendered = format!("{err}");
        assert!(
            rendered.contains("io"),
            "Display must mention the surface; got {rendered}"
        );
        assert!(
            rendered.contains("io.read_text"),
            "Display must mention the function name; got {rendered}"
        );
        assert!(
            rendered.contains("not built in this runtime yet") && !rendered.contains("33S"),
            "Display says it is not built, and names no internal task; got {rendered}"
        );
    }

    /// Slice 33S0 — `SurfaceNotImplemented` is distinguishable
    /// from `QuarantineViolation` at the variant level. Pre-fix
    /// the ffi_bridge stubs would have had to return a generic
    /// `Other(...)` which can't be matched cleanly; the new
    /// variant lets call sites pattern-match precisely.
    #[test]
    fn surface_not_implemented_is_a_distinct_variant_from_quarantine_violation() {
        let surface_err = RuntimeError::SurfaceNotImplemented {
            surface: "http".to_string(),
            function: "http.post_json".to_string(),
        };
        let quarantine_err = RuntimeError::QuarantineViolation {
            surface: "http".to_string(),
            detail: "POST to api.example.com".to_string(),
        };

        assert!(matches!(
            surface_err,
            RuntimeError::SurfaceNotImplemented { .. }
        ));
        assert!(matches!(
            quarantine_err,
            RuntimeError::QuarantineViolation { .. }
        ));
        assert!(!matches!(
            surface_err,
            RuntimeError::QuarantineViolation { .. }
        ));
    }
}
