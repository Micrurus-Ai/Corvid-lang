mod approval_outcome;
mod cursor;
mod differential;
mod event_classify;
mod image_arguments;
mod model_calls;
pub use model_calls::ReplayedModelCall;
mod mutation;
mod mutation_session;
mod mutation_validate;
mod redrawn_tokens;
pub(crate) mod reply_type;
mod result_factory;
mod scrubbed_results;
mod substitute;
mod zone_rules;

use event_classify::{display_step, event_to_json};
use mutation_validate::{
    mutated_approval_result, mutated_json_result, mutated_llm_result, validate_mutation,
};
use result_factory::{
    next_approval_outcome_event, replayed_approval_result, replayed_event_json,
    replayed_json_result,
};

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::errors::RuntimeError;
use crate::llm::{LlmRegistry, LlmRequestRef, LlmResponse, TokenUsage};
pub use approval_outcome::{ReplayApprovalDecision, ReplayApprovalOutcome};
use corvid_trace_schema::{
    read_events_from_path, validate_supported_schema, TraceEvent,
};
use cursor::TraceCursor;
pub use differential::{
    LlmDivergence, ModelDivergence, ReplayDifferentialReport, RunCompletionDivergence, SubstitutionDivergence,
};
// `ReplayDivergence` moved to `corvid-runtime-core` in slice
// 33J7b-3d so the wasm-clean errors module can reference it
// without dragging the rest of replay::* into core. Re-exported
// here so existing `corvid_runtime::replay::ReplayDivergence`
// paths keep resolving (D6 contract).
pub use corvid_runtime_core::replay_divergence::ReplayDivergence;
pub use mutation::{MutationDivergence, ReplayMutationReport};
use mutation_session::{ReplayMutation, ReplayMutationState};
use substitute::is_initial_metadata;
pub(crate) use substitute::is_dispatch_metadata;
use redrawn_tokens::ReplayRedrawnTokens;
use scrubbed_results::ReplayScrubbedResults;
use zone_rules::ReplayZoneRules;

/// Reserved key under which a FAILING tool records its error message in
/// the substituted `ToolResult` (slice 52d-3), so replay reproduces the
/// tool failure as an `Err` instead of diverging on a missing result.
/// A run whose `parallel` arm fails — and thereby triggers reversibility-
/// guarded cancellation — is only replayable because the failure is
/// recorded here.
pub const CORVID_TOOL_ERROR_KEY: &str = "__corvid_tool_error__";

/// Reserved key beside [`CORVID_TOOL_ERROR_KEY`] saying whether the
/// failure was an outage (`RuntimeError::is_outage`), so a replay
/// retries and catches exactly what the recorded run did.
pub const CORVID_OUTAGE_KEY: &str = "__corvid_outage__";

/// Reserved key beside [`CORVID_OUTAGE_KEY`] naming an outage's kind
/// (`FailureKind::name`), so a replayed fallback reads the same
/// `failure.kind` the recorded run did.
pub const CORVID_FAILURE_KIND_KEY: &str = "__corvid_failure_kind__";

/// Reserved key naming the call a recorded failure names itself
/// (`RuntimeError::failed_call`), so a replayed `failure.call` matches.
pub const CORVID_FAILED_CALL_KEY: &str = "__corvid_failed_call__";

/// How a failed call is recorded: its message, whether it was an outage
/// and of what kind, and the call it names. Every place that records a
/// failure goes through this.
pub fn recorded_failure(error: &RuntimeError) -> serde_json::Value {
    let mut recorded = serde_json::json!({ CORVID_TOOL_ERROR_KEY: error.to_string(), CORVID_OUTAGE_KEY: error.is_outage() });
    if let Some(kind) = error.outage_kind() {
        recorded[CORVID_FAILURE_KIND_KEY] = serde_json::Value::String(kind.name().to_string());
    }
    if let Some(call) = error.failed_call() {
        recorded[CORVID_FAILED_CALL_KEY] = serde_json::Value::String(call);
    }
    recorded
}

/// The failure a replay serves for a recorded one. A trace written
/// before failures recorded whether they were outages says nothing, and
/// is not an outage, as such a failure replayed before. One written
/// before outages recorded their kind is replayed as a `Tool` outage,
/// with a warning, since a fallback may read its kind.
pub fn replayed_failure(recorded: &serde_json::Value) -> Option<RuntimeError> {
    let message = recorded.get(CORVID_TOOL_ERROR_KEY)?.as_str()?.to_string();
    let outage = recorded.get(CORVID_OUTAGE_KEY).and_then(serde_json::Value::as_bool).unwrap_or(false);
    let named = recorded.get(CORVID_FAILURE_KIND_KEY).and_then(serde_json::Value::as_str).and_then(corvid_ast::FailureKind::from_name);
    let kind = match (outage, named) {
        (false, _) => None,
        (true, Some(kind)) => Some(kind),
        (true, None) => {
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| {
                say!(
                    "warning: this trace was recorded before failures kept their kind; a caught failure replays as a `Tool` failure"
                )
            });
            Some(corvid_ast::FailureKind::Tool)
        }
    };
    let call = recorded.get(CORVID_FAILED_CALL_KEY).and_then(serde_json::Value::as_str).map(str::to_string);
    Some(RuntimeError::Recorded { message, kind, call })
}

#[derive(Debug, Clone)]
enum ReplayMode {
    Substitute,
    Differential {
        model: String,
        report: Arc<Mutex<ReplayDifferentialReport>>,
    },
    Mutation(ReplayMutation),
}

#[derive(Debug, Clone)]
pub struct ReplaySource {
    path: PathBuf,
    events: Arc<Vec<TraceEvent>>,
    cursor: Arc<Mutex<TraceCursor>>,
    initial_rollout_seed: u64,
    mode: ReplayMode,
    /// The recorded per-`parallel`-block arm outcomes (slice 52d-3), in
    /// block-ENTRY order — the order the `parallel.scheduled` events
    /// appear, which (because arm buffers flush in arm order) matches
    /// the order a sequential replay enters blocks, including nested
    /// ones. `parallel_cursor` hands them out one block-entry at a time.
    parallel_outcomes: Arc<Vec<RecordedParallelOutcomes>>,
    parallel_cursor: Arc<std::sync::atomic::AtomicUsize>,
    /// B06 — the recording's tz database, for warnings at zone-dependent
    /// operations whose rules may have changed since.
    zone_rules: ReplayZoneRules,
    /// Warnings for substituted tool and prompt results whose record had
    /// a secret's text scrubbed or replaced by `<redacted>`.
    scrubbed_results: ReplayScrubbedResults,
    /// Warnings for `random_token` calls replay re-drew, because the
    /// trace never holds a token.
    redrawn_tokens: ReplayRedrawnTokens,
    /// The environment's secrets, as the replaying run's own trace
    /// replaces them. A live call and its record are both compared with
    /// these replaced (the record when it is loaded), so a call that
    /// passed a secret (whole, or inside a longer value) matches a record
    /// that holds `<redacted>` there or, written by an earlier release,
    /// the secret itself; and a divergence message never prints it.
    redaction: crate::redact::RedactionSet,
}

/// One recorded `parallel` arm's terminal state (slice 52d-3).
#[derive(Debug, Clone)]
pub struct RecordedParallelArm {
    pub name: String,
    /// `"completed"` / `"errored"` / `"cancelled"`.
    pub outcome: String,
    pub crossed_irreversible: bool,
    /// The tool-dispatch count at which the arm terminated.
    pub dispatch_count: usize,
}

/// The recorded arm outcomes of one `parallel` block, in arm order.
#[derive(Debug, Clone, Default)]
pub struct RecordedParallelOutcomes {
    pub arms: Vec<RecordedParallelArm>,
}

impl RecordedParallelOutcomes {
    /// If arm `i` (expected to be named `name`) was recorded as
    /// `cancelled`, return its recorded dispatch boundary; otherwise
    /// `None`. Guards against a corrupt record whose arm name/index
    /// disagrees with the source — a mismatch is treated as "not
    /// cancelled" so replay never invents a cancellation.
    pub fn cancelled_arm_dispatch_count(&self, i: usize, name: &str) -> Option<usize> {
        let arm = self.arms.get(i)?;
        if arm.name != name {
            return None;
        }
        (arm.outcome == "cancelled").then_some(arm.dispatch_count)
    }

    /// Whether this record has an arm for every index `0..arm_count`
    /// with matching names — used to detect a corrupt/missing record.
    pub fn matches_arm_names(&self, names: &[&str]) -> bool {
        self.arms.len() == names.len()
            && self.arms.iter().zip(names).all(|(a, n)| a.name == *n)
    }
}

/// Bracket-match `parallel.scheduled` (block entry) ↔ `parallel.outcomes`
/// (block exit) host events into per-block records, indexed by ENTRY
/// order. A stack handles nesting: an `outcomes` event closes the most
/// recently opened `scheduled`. A `scheduled` with no matching
/// `outcomes` (truncated/corrupt trace) yields an empty record, so
/// replay caps nothing for it (best-effort, never invents a cancel).
fn compute_parallel_outcomes(events: &[TraceEvent]) -> Vec<RecordedParallelOutcomes> {
    let mut by_entry: Vec<RecordedParallelOutcomes> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for ev in events {
        let TraceEvent::HostEvent { name, payload, .. } = ev else {
            continue;
        };
        if name == crate::parallel_events::PARALLEL_SCHEDULED {
            open.push(by_entry.len());
            by_entry.push(RecordedParallelOutcomes::default());
        } else if name == crate::parallel_events::PARALLEL_OUTCOMES {
            if let Some(idx) = open.pop() {
                by_entry[idx] = parse_parallel_outcomes(payload);
            }
        }
    }
    by_entry
}

fn parse_parallel_outcomes(payload: &serde_json::Value) -> RecordedParallelOutcomes {
    let arms = payload
        .get("arms")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .map(|a| RecordedParallelArm {
                    name: a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    outcome: a
                        .get("outcome")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    crossed_irreversible: a
                        .get("crossed_irreversible")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    dispatch_count: a
                        .get("dispatch_count")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize,
                })
                .collect()
        })
        .unwrap_or_default();
    RecordedParallelOutcomes { arms }
}

impl ReplaySource {
    /// Recover an unpinned prompt's model from the next recorded model exchange.
    pub(crate) fn next_model(&self) -> Option<&str> {
        let next = self.cursor.lock().unwrap().current_step();
        self.events.get(next..)?.iter().find_map(|event| match event {
            TraceEvent::LlmCall { model: Some(name), .. } => Some(name.as_str()),
            _ => None,
        })
    }

    /// A trace from either tier: replay compares every substituted call
    /// exactly, so a trace the replaying tier would record differently
    /// stops with a divergence naming the first event that differs
    /// (native dispatch N5).
    pub fn from_path(path: impl Into<PathBuf>) -> Result<Self, RuntimeError> {
        Self::load(path.into(), ReplayMode::Substitute)
    }

    pub fn from_path_with_model(
        path: impl Into<PathBuf>,
        model: impl Into<String>,
    ) -> Result<Self, RuntimeError> {
        Self::load(
            path.into(),
            ReplayMode::Differential {
                model: model.into(),
                report: Arc::new(Mutex::new(ReplayDifferentialReport::default())),
            },
        )
    }

    pub fn from_path_with_mutation(
        path: impl Into<PathBuf>,
        step_1based: usize,
        replacement: serde_json::Value,
    ) -> Result<Self, RuntimeError> {
        Self::load(
            path.into(),
            ReplayMode::Mutation(ReplayMutation {
                step_1based,
                replacement,
                report: Arc::new(Mutex::new(ReplayMutationReport::default())),
                state: Arc::new(Mutex::new(ReplayMutationState::default())),
            }),
        )
    }

    fn load(
        path: PathBuf,
        mode: ReplayMode,
    ) -> Result<Self, RuntimeError> {
        let events = read_events_from_path(&path).map_err(|err| RuntimeError::ReplayTraceLoad {
            path: path.clone(),
            message: err.to_string(),
        })?;
        if events.is_empty() {
            return Err(RuntimeError::ReplayTraceLoad {
                path,
                message: "trace is empty".into(),
            });
        }
        validate_supported_schema(&events).map_err(|err| RuntimeError::ReplayTraceLoad {
            path: path.clone(),
            message: err.to_string(),
        })?;
        let recorded_tzdb = match events.first() {
            Some(TraceEvent::SchemaHeader { tzdb_version, .. }) => tzdb_version.clone(),
            _ => None,
        };
        // Either tier's trace replays here; the writer is not checked.
        match events.first() {
            Some(TraceEvent::SchemaHeader { .. }) => {}
            _ => {
                return Err(RuntimeError::ReplayTraceLoad {
                    path,
                    message: "trace is missing a schema header".into(),
                });
            }
        }

        let initial_rollout_seed = events
            .iter()
            .find_map(|event| match event {
                TraceEvent::SeedRead { purpose, value, .. }
                    if purpose == "rollout_default_seed" =>
                {
                    Some(*value)
                }
                _ => None,
            })
            .ok_or_else(|| RuntimeError::ReplayTraceLoad {
                path: path.clone(),
                message: "trace is missing rollout_default_seed".into(),
            })?;

        let start_index = events
            .iter()
            .position(|event| !is_initial_metadata(event))
            .ok_or_else(|| RuntimeError::ReplayTraceLoad {
                path: path.clone(),
                message: "trace contains no executable events".into(),
            })?;

        if let ReplayMode::Mutation(mutation) = &mode {
            validate_mutation(&path, &events, mutation.step_1based, &mutation.replacement)?;
        }

        let parallel_outcomes = compute_parallel_outcomes(&events);

        // Both sides of every comparison take the same form: a live call
        // is redacted before it is compared, and so is each recorded
        // event here. A trace written by an earlier release, which could
        // leave a secret in an event, then still matches a live run with
        // that secret set, and no divergence message prints it.
        let redaction = crate::redact::RedactionSet::from_env();
        let events: Vec<TraceEvent> = if redaction.is_empty() {
            events
        } else {
            events.into_iter().map(|event| redaction.redact_event(event)).collect()
        };

        Ok(Self {
            path,
            events: Arc::new(events),
            cursor: Arc::new(Mutex::new(TraceCursor::new(start_index))),
            initial_rollout_seed,
            mode,
            parallel_outcomes: Arc::new(parallel_outcomes),
            parallel_cursor: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            zone_rules: ReplayZoneRules::new(recorded_tzdb),
            scrubbed_results: ReplayScrubbedResults::default(),
            redrawn_tokens: ReplayRedrawnTokens::default(),
            redaction,
        })
    }

    /// B06 — reports a zone-dependent operation; returns the warning
    /// the first time this operation and zone may differ from the
    /// recording's tz database.
    pub(crate) fn note_zone_rules_use(&self, operation: &str, zone: &str) -> Option<String> {
        self.zone_rules.note_use(operation, zone)
    }

    pub(crate) fn zone_rules_warnings(&self) -> Vec<String> {
        self.zone_rules.warnings()
    }

    /// The warnings for substituted tool results whose record had a
    /// secret's text scrubbed.
    pub(crate) fn secret_scrub_warnings(&self) -> Vec<String> {
        self.scrubbed_results.warnings()
    }

    /// The warnings for tokens replay drew afresh.
    pub(crate) fn redrawn_token_warnings(&self) -> Vec<String> {
        self.redrawn_tokens.warnings()
    }

    /// Hand out the next recorded `parallel` block's arm outcomes, in
    /// block-entry order (slice 52d-3). The interpreter calls this once
    /// per `parallel` block it enters on replay; because a sequential
    /// replay enters blocks in the same order they were recorded
    /// (arm-ordered buffers preserve nesting order), the Nth call
    /// returns the Nth block's record.
    pub fn next_parallel_block_outcomes(&self) -> Option<RecordedParallelOutcomes> {
        let idx = self
            .parallel_cursor
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.parallel_outcomes.get(idx).cloned()
    }

    pub fn initial_rollout_seed(&self) -> u64 {
        self.initial_rollout_seed
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn live_model_override(&self) -> Option<&str> {
        match &self.mode {
            ReplayMode::Substitute => None,
            ReplayMode::Differential { model, .. } => Some(model.as_str()),
            ReplayMode::Mutation(_) => None,
        }
    }

    pub fn uses_live_llm(&self) -> bool {
        matches!(self.mode, ReplayMode::Differential { .. })
    }

    pub fn differential_report(&self) -> Option<ReplayDifferentialReport> {
        match &self.mode {
            ReplayMode::Substitute | ReplayMode::Mutation(_) => None,
            ReplayMode::Differential { report, .. } => Some(report.lock().unwrap().clone()),
        }
    }

    pub fn mutation_report(&self) -> Option<ReplayMutationReport> {
        match &self.mode {
            ReplayMode::Mutation(mutation) => Some(mutation.report.lock().unwrap().clone()),
            ReplayMode::Substitute | ReplayMode::Differential { .. } => None,
        }
    }

    pub fn prepare_run(&self, agent: &str, args: &[serde_json::Value]) -> Result<(), RuntimeError> {
        let args = self.redaction.recorded_args(args);
        let args: &[serde_json::Value] = &args;
        let mut cursor = self.cursor.lock().unwrap();
        cursor
            .expect_next(
                &self.events,
                |event| {
                    matches!(
                        event,
                        TraceEvent::RunStarted {
                            agent: expected_agent,
                            args: expected_args,
                            ..
                        } if expected_agent == agent && expected_args == args
                    )
                },
                "run_started",
                format!(
                    "agent={agent} args={}",
                    serde_json::Value::Array(args.to_vec())
                ),
            )
            .map(|_| ())
            .map_err(RuntimeError::ReplayDivergence)
    }

    pub fn complete_run(
        &self,
        ok: bool,
        result: Option<&serde_json::Value>,
        error: Option<&str>,
    ) -> Result<(), RuntimeError> {
        // Compared in the form the trace holds them, secrets replaced.
        let result = result.map(|result| self.redaction.redact_within_value(result.clone()));
        let result = result.as_ref();
        let error = error.map(|error| self.redaction.recorded_text(error));
        let error = error.as_deref();
        let mut cursor = self.cursor.lock().unwrap();
        match &self.mode {
            ReplayMode::Substitute => {
                cursor
                    .expect_next(
                        &self.events,
                        |event| {
                            matches!(
                                event,
                                TraceEvent::RunCompleted {
                                    ok: expected_ok,
                                    result: expected_result,
                                    error: expected_error,
                                    ..
                                } if *expected_ok == ok
                                    && expected_result.as_ref() == result
                                    && same_error(expected_error.as_deref(), error)
                            )
                        },
                        "run_completed",
                        format!(
                            "ok={ok} result={} error={}",
                            result.cloned().unwrap_or(serde_json::Value::Null),
                            error.unwrap_or("<none>")
                        ),
                    )
                    .map_err(RuntimeError::ReplayDivergence)?;
            }
            ReplayMode::Differential { .. } => {
                let step = display_step(cursor.next_event_step(&self.events));
                match cursor.next_event(&self.events) {
                    TraceEvent::RunCompleted {
                        ok: recorded_ok,
                        result: recorded_result,
                        error: recorded_error,
                        ..
                    } => {
                        if recorded_ok != ok
                            || recorded_result.as_ref() != result
                            || !same_error(recorded_error.as_deref(), error)
                        {
                            self.record_run_completion_divergence(RunCompletionDivergence {
                                step,
                                recorded_ok,
                                recorded_result,
                                recorded_error,
                                live_ok: ok,
                                live_result: result.cloned(),
                                live_error: error.map(str::to_string),
                            });
                        }
                    }
                    other => {
                        return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                            step: cursor.current_step() - 1,
                            expected: other,
                            got_kind: "run_completed",
                            got_description: format!(
                                "ok={ok} result={} error={}",
                                result.cloned().unwrap_or(serde_json::Value::Null),
                                error.unwrap_or("<none>")
                            ),
                        }));
                    }
                }
            }
            ReplayMode::Mutation(_) => {
                let step = display_step(cursor.next_event_step(&self.events));
                match cursor.next_event(&self.events) {
                    TraceEvent::RunCompleted {
                        ok: recorded_ok,
                        result: recorded_result,
                        error: recorded_error,
                        ..
                    } => {
                        if recorded_ok != ok
                            || recorded_result.as_ref() != result
                            || !same_error(recorded_error.as_deref(), error)
                        {
                            self.record_mutation_run_completion_divergence(
                                RunCompletionDivergence {
                                    step,
                                    recorded_ok,
                                    recorded_result,
                                    recorded_error,
                                    live_ok: ok,
                                    live_result: result.cloned(),
                                    live_error: error.map(str::to_string),
                                },
                            );
                        }
                    }
                    other => {
                        return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                            step: cursor.current_step() - 1,
                            expected: other,
                            got_kind: "run_completed",
                            got_description: format!(
                                "ok={ok} result={} error={}",
                                result.cloned().unwrap_or(serde_json::Value::Null),
                                error.unwrap_or("<none>")
                            ),
                        }));
                    }
                }
            }
        }
        cursor
            .finish(&self.events)
            .map_err(RuntimeError::ReplayDivergence)
    }

    /// A tool that replay re-executes instead of substituting (the
    /// secret reads, whose recorded result is redacted) steps past its
    /// recorded call and result, so the calls after it stay aligned with
    /// the trace. A trace that does not hold them at this point is
    /// accepted unchanged: the call itself is re-executed either way.
    pub fn step_past_reexecuted_tool_call(&self, tool: &str, args: &[serde_json::Value]) {
        let args = self.redaction.recorded_args(args);
        let args: &[serde_json::Value] = &args;
        let mut cursor = self.cursor.lock().unwrap();
        let stepped = cursor.advance_if(&self.events, |event| {
            matches!(
                event,
                TraceEvent::ToolCall { tool: recorded_tool, args: recorded_args, .. }
                    if recorded_tool == tool && recorded_args == args
            )
        });
        if stepped {
            cursor.advance_if(&self.events, |event| {
                matches!(event, TraceEvent::ToolResult { tool: recorded_tool, .. } if recorded_tool == tool)
            });
        }
    }

    /// A `random_token` call, which replay draws afresh because its
    /// recorded result is `<redacted>`: steps past the recorded call
    /// and result, as for a re-read secret, and warns.
    pub fn step_past_redrawn_token(&self, tool: &str, args: &[serde_json::Value]) {
        self.step_past_reexecuted_tool_call(tool, args);
        self.redrawn_tokens.note(tool);
    }

    pub fn replay_tool_call(
        &self,
        tool: &str,
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, RuntimeError> {
        self.replay_tool(tool, args, false)
    }

    /// The recorded result of a streamed tool or connector call. Its
    /// result is recorded when the stream ends, after the events of the
    /// loop that read it, so it is read from wherever it lies ahead.
    pub fn replay_tool_stream(
        &self,
        tool: &str,
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, RuntimeError> {
        self.replay_tool(tool, args, true)
    }

    /// Refuses a trace that recorded the call `name`, or a question to
    /// approve it, under the usual name two imports then shared. This
    /// program names them apart, so a trace of it never holds that name;
    /// one that does was recorded before they were told apart, when one
    /// import's function ran for both.
    fn refuse_a_name_two_imports_shared(&self, name: &str) -> Result<(), RuntimeError> {
        let Some(usual) = crate::python_calls::usual_name(name) else { return Ok(()) };
        let shared = self.events.iter().any(|event| match event {
            TraceEvent::ToolCall { tool, .. } => tool == usual,
            TraceEvent::ApprovalRequest { label, .. } => label == usual,
            _ => false,
        });
        if !shared {
            return Ok(());
        }
        Err(RuntimeError::ReplayTraceLoad {
            path: self.path.clone(),
            message: format!(
                "it was recorded when two imports of this program were both called `{usual}`, and it does not say which of them ran. Record it again; this program calls them by names of their own, such as `{name}`"
            ),
        })
    }

    fn replay_tool(&self, tool: &str, args: &[serde_json::Value], streamed: bool) -> Result<serde_json::Value, RuntimeError> {
        self.refuse_a_name_two_imports_shared(tool)?;
        let args = self.redaction.recorded_args(args);
        let args: &[serde_json::Value] = &args;
        let mut cursor = self.cursor.lock().unwrap();
        match &self.mode {
            ReplayMode::Substitute => {
                cursor
                    .expect_next(
                        &self.events,
                        |event| {
                            matches!(
                                event,
                                TraceEvent::ToolCall {
                                    tool: expected_tool,
                                    args: expected_args,
                                    ..
                                } if expected_tool == tool && expected_args == args
                            )
                        },
                        "tool_call",
                        format!(
                            "tool={tool} args={}",
                            serde_json::Value::Array(args.to_vec())
                        ),
                    )
                    .map_err(RuntimeError::ReplayDivergence)?;
            }
            ReplayMode::Differential { .. } => {
                let step = display_step(cursor.next_event_step(&self.events));
                match cursor.next_event(&self.events) {
                    TraceEvent::ToolCall {
                        tool: expected_tool,
                        args: expected_args,
                        ..
                    } => {
                        if expected_tool != tool || expected_args != args {
                            self.record_substitution_divergence(SubstitutionDivergence {
                                step,
                                expected: TraceEvent::ToolCall {
                                    ts_ms: 0,
                                    run_id: String::new(),
                                    tool: expected_tool,
                                    args: expected_args,
                                },
                                got_kind: "tool_call".into(),
                                got_description: format!(
                                    "tool={tool} args={}",
                                    serde_json::Value::Array(args.to_vec())
                                ),
                            });
                        }
                    }
                    other => {
                        return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                            step: cursor.current_step() - 1,
                            expected: other,
                            got_kind: "tool_call",
                            got_description: format!(
                                "tool={tool} args={}",
                                serde_json::Value::Array(args.to_vec())
                            ),
                        }));
                    }
                }
            }
            ReplayMode::Mutation(mutation) => {
                let step = mutation.next_step();
                let recorded_call = if step < mutation.step_1based {
                    cursor
                        .expect_next(
                            &self.events,
                            |event| {
                                matches!(
                                    event,
                                    TraceEvent::ToolCall {
                                        tool: expected_tool,
                                        args: expected_args,
                                        ..
                                    } if expected_tool == tool && expected_args == args
                                )
                            },
                            "tool_call",
                            format!(
                                "tool={tool} args={}",
                                serde_json::Value::Array(args.to_vec())
                            ),
                        )
                        .map_err(RuntimeError::ReplayDivergence)?
                } else {
                    let recorded = cursor.next_event(&self.events);
                    if !matches!(
                        &recorded,
                        TraceEvent::ToolCall {
                            tool: expected_tool,
                            args: expected_args,
                            ..
                        } if expected_tool == tool && expected_args == args
                    ) {
                        self.record_mutation_divergence(MutationDivergence {
                            step,
                            kind: "tool_call".into(),
                            recorded: event_to_json(&recorded),
                            got: serde_json::json!({
                                "tool": tool,
                                "args": args,
                            }),
                        });
                    }
                    recorded
                };
                let recorded_result = tool_result(&mut cursor, &self.events, tool, streamed);
                if step == mutation.step_1based {
                    return mutated_json_result(mutation, &recorded_call, recorded_result);
                }
                return replayed_json_result(tool, self.scrubbed_results.unwrap(tool, recorded_result));
            }
        }
        let recorded_result = tool_result(&mut cursor, &self.events, tool, streamed);
        replayed_json_result(tool, self.scrubbed_results.unwrap(tool, recorded_result))
    }

    fn llm_call_matches(
        event: &TraceEvent,
        prompt: &str,
        recorded_model: Option<&str>,
        recorded_model_version: Option<&str>,
        rendered: &str,
        args: &[serde_json::Value],
        output_schema: Option<&serde_json::Value>,
    ) -> bool {
        matches!(
            event,
            TraceEvent::LlmCall {
                prompt: expected_prompt,
                model: expected_model,
                model_version: expected_model_version,
                rendered: expected_rendered,
                args: expected_args,
                output_schema: expected_output_schema,
                ..
            } if expected_prompt == prompt
                && expected_model.as_deref() == recorded_model
                && expected_model_version.as_deref() == recorded_model_version
                && (Self::rendered_matches(expected_rendered.as_deref(), rendered)
                    || expected_rendered.as_deref().is_some_and(|text| image_arguments::as_sent_today(text, expected_args).iter().any(|text| Self::rendered_matches(Some(text), rendered))))
                && Self::llm_args_match(expected_args, args)
                && reply_type::matches(expected_output_schema.as_ref(), output_schema)
        )
    }

    /// A divergence at a model call, told as a changed return type when
    /// that is what changed.
    fn llm_call_divergence(mut divergence: ReplayDivergence, prompt: &str, output_schema: Option<&serde_json::Value>, output_type: Option<&str>) -> RuntimeError {
        if let Some(changed) = reply_type::change(&divergence.expected, prompt, output_schema, output_type) {
            divergence.got_description = changed;
        }
        RuntimeError::ReplayDivergence(divergence)
    }

    /// A call's text matches the recording's: the same text, or, for a
    /// `with repair N` retry on both sides, a retry of the same prompt text
    /// for the same refused reply. Why the reply was refused is not
    /// compared: it follows from the reply and the prompt's type, and its
    /// words belong to the release that wrote them, so a trace recorded
    /// before a rewording still replays.
    fn rendered_matches(expected: Option<&str>, actual: &str) -> bool {
        expected.is_some_and(|expected| {
            crate::prompt_repair::RepairRetry::ask_the_same(
                expected,
                actual,
                |recorded, live| Self::rendered_matches_grounded_timestamp(Some(recorded), live),
                |recorded, live| Self::args_match_grounded_timestamp(std::slice::from_ref(recorded), std::slice::from_ref(live)),
            )
        })
    }

    /// A model call's arguments match the recording's: the same, or, for a
    /// function-calling prompt's retry turn, the same conversation with the
    /// same refused reply, whatever words said why it was refused
    /// (`prompt_repair::args_by_what_they_answer`), as a retry's text is
    /// matched in [`Self::rendered_matches`].
    fn llm_args_match(expected: &[serde_json::Value], actual: &[serde_json::Value]) -> bool {
        Self::args_match_grounded_timestamp(expected, actual)
            || match (crate::prompt_repair::args_by_what_they_answer(expected), crate::prompt_repair::args_by_what_they_answer(actual)) {
                (Some(expected), Some(actual)) => Self::args_match_grounded_timestamp(&expected, &actual),
                _ => false,
            }
    }

    fn rendered_matches_grounded_timestamp(expected: Option<&str>, actual: &str) -> bool {
        expected.is_some_and(|expected| {
            let normalize = |s: &str| {
                // Normalize CRLF → LF before comparing. A Corvid source
                // file checked out on Windows with `core.autocrlf=true`
                // contains `\r\n`; the same file on Linux contains
                // `\n`. The recorded trace's `rendered` field reflects
                // whichever line endings the recording host saw, and
                // the live replay reflects the *replay host*'s line
                // endings. Without this normalization an LF-recorded
                // trace can never match a CRLF-rendered live string,
                // even though the prompt is semantically identical.
                // The `.gitattributes` rule that forces `*.cor text
                // eol=lf` is the long-term fix; this normalization is
                // belt-and-braces for hosts that still have CRLF
                // copies in their working tree.
                Self::normalize_grounded_timestamps_in_str(&s.replace("\r\n", "\n"))
            };
            expected == actual || normalize(expected) == normalize(actual)
        })
    }

    fn args_match_grounded_timestamp(
        expected: &[serde_json::Value],
        actual: &[serde_json::Value],
    ) -> bool {
        expected == actual
            || Self::normalize_grounded_timestamps_in_values(expected)
                == Self::normalize_grounded_timestamps_in_values(actual)
    }

    fn normalize_grounded_timestamps_in_values(
        values: &[serde_json::Value],
    ) -> Vec<serde_json::Value> {
        values
            .iter()
            .map(Self::normalize_grounded_timestamp_value)
            .collect()
    }

    fn normalize_grounded_timestamp_value(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Array(items) => serde_json::Value::Array(
                items
                    .iter()
                    .map(Self::normalize_grounded_timestamp_value)
                    .collect(),
            ),
            serde_json::Value::Object(map) => {
                let mut map = map.clone();
                if map.contains_key("timestamp_ms")
                    && map.get("kind").and_then(serde_json::Value::as_str) == Some("retrieval")
                {
                    map.insert(
                        "timestamp_ms".into(),
                        serde_json::json!("replay-grounded-ts"),
                    );
                }
                for value in map.values_mut() {
                    *value = Self::normalize_grounded_timestamp_value(value);
                }
                serde_json::Value::Object(map)
            }
            other => other.clone(),
        }
    }

    fn normalize_grounded_timestamps_in_str(input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        const KEY: &str = "\"timestamp_ms\":";
        while let Some(index) = rest.find(KEY) {
            let (prefix, suffix) = rest.split_at(index);
            out.push_str(prefix);
            out.push_str(KEY);
            out.push_str("\"replay-grounded-ts\"");
            let mut tail = &suffix[KEY.len()..];
            while let Some(ch) = tail.chars().next() {
                if ch.is_ascii_digit() {
                    tail = &tail[ch.len_utf8()..];
                } else {
                    break;
                }
            }
            rest = tail;
        }
        out.push_str(rest);
        out
    }

    pub async fn replay_llm_call(
        &self,
        prompt: &str,
        recorded_model: Option<&str>,
        recorded_model_version: Option<&str>,
        rendered: &str,
        args: &[serde_json::Value],
        live_req: LlmRequestRef<'_>,
        llms: &LlmRegistry,
        streamed: bool,
    ) -> Result<LlmResponse, RuntimeError> {
        let args = self.redaction.recorded_args(args);
        let args: &[serde_json::Value] = &args;
        let rendered = self.redaction.recorded_text(rendered);
        let rendered: &str = &rendered;
        let mut replayed_chunk_boundaries: Option<Vec<u64>> = None;
        let mut from_cache = false;
        // A streamed prompt's result is recorded when its stream ends,
        // after the events of the loop that read it, so it is read from
        // wherever it lies ahead; any other call's result comes next.
        let result_matches = |event: &TraceEvent| {
            matches!(event, TraceEvent::LlmResult { prompt: expected_prompt, model: expected_model, model_version: expected_model_version, .. }
                if expected_prompt == prompt
                    && expected_model.as_deref() == recorded_model
                    && expected_model_version.as_deref() == recorded_model_version)
        };
        let next_result = |cursor: &mut TraceCursor| -> TraceEvent {
            if streamed {
                cursor.take_ahead(&self.events, result_matches).unwrap_or_else(|| TraceEvent::RunCompleted {
                    ts_ms: 0,
                    run_id: "<eof>".into(),
                    ok: false,
                    result: None,
                    error: Some(format!("the trace holds no result for the streamed prompt `{prompt}`")),
                })
            } else {
                cursor.next_event(&self.events)
            }
        };
        let (result_step, recorded_result) = {
            let mut cursor = self.cursor.lock().unwrap();
            match &self.mode {
                ReplayMode::Substitute | ReplayMode::Differential { .. } => {
                    cursor
                        .expect_next(
                            &self.events,
                            |event| {
                                Self::llm_call_matches(
                                    event,
                                    prompt,
                                    recorded_model,
                                    recorded_model_version,
                                    rendered,
                                    args,
                                    live_req.output_schema,
                                )
                            },
                            "llm_call",
                            format!(
                                "prompt={prompt} model={} args={}",
                                recorded_model.unwrap_or("<none>"),
                                serde_json::Value::Array(args.to_vec())
                            ),
                        )
                        .map_err(|divergence| Self::llm_call_divergence(divergence, prompt, live_req.output_schema, live_req.output_type))?;
                    from_cache = cursor.answered_from_cache(&self.events);
                    let result_step = display_step(cursor.next_event_step(&self.events));
                    let recorded_result = match next_result(&mut cursor) {
                        TraceEvent::LlmResult {
                            prompt: expected_prompt,
                            model: expected_model,
                            model_version: expected_model_version,
                            result,
                            chunk_boundaries,
                            ..
                        } if expected_prompt == prompt
                            && expected_model.as_deref() == recorded_model
                            && expected_model_version.as_deref() == recorded_model_version =>
                        {
                            // Streamed-response boundaries (46d)
                            // travel with the substituted value.
                            replayed_chunk_boundaries = chunk_boundaries;
                            result
                        }
                        other => {
                            return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                                step: cursor.current_step() - 1,
                                expected: other,
                                got_kind: "llm_result",
                                got_description: format!(
                                    "prompt={prompt} model={}",
                                    recorded_model.unwrap_or("<none>")
                                ),
                            }));
                        }
                    };
                    (result_step, recorded_result)
                }
                ReplayMode::Mutation(mutation) => {
                    let step = mutation.next_step();
                    let recorded_call = if step < mutation.step_1based {
                        cursor
                            .expect_next(
                                &self.events,
                                |event| {
                                    Self::llm_call_matches(
                                        event,
                                        prompt,
                                        recorded_model,
                                        recorded_model_version,
                                        rendered,
                                        args,
                                        live_req.output_schema,
                                    )
                                },
                                "llm_call",
                                format!(
                                    "prompt={prompt} model={} args={}",
                                    recorded_model.unwrap_or("<none>"),
                                    serde_json::Value::Array(args.to_vec())
                                ),
                            )
                            .map_err(|divergence| Self::llm_call_divergence(divergence, prompt, live_req.output_schema, live_req.output_type))?
                    } else {
                        let recorded = cursor.next_event(&self.events);
                        if !Self::llm_call_matches(
                            &recorded,
                            prompt,
                            recorded_model,
                            recorded_model_version,
                            rendered,
                            args,
                            live_req.output_schema,
                        ) {
                            self.record_mutation_divergence(MutationDivergence {
                                step,
                                kind: "llm_call".into(),
                                recorded: event_to_json(&recorded),
                                got: serde_json::json!({
                                    "prompt": prompt,
                                    "model": recorded_model,
                                    "model_version": recorded_model_version,
                                    "rendered": rendered,
                                    "args": args,
                                    "output_schema": reply_type::recorded(live_req.output_schema),
                                }),
                            });
                        }
                        recorded
                    };
                    let recorded_result = next_result(&mut cursor);
                    if step == mutation.step_1based {
                        return mutated_llm_result(mutation, &recorded_call, recorded_result);
                    }
                    (step, replayed_event_json(&recorded_result))
                }
            }
        };

        match &self.mode {
            ReplayMode::Substitute => {
                self.scrubbed_results.warn_if_redacted("prompt", prompt, &recorded_result);
                let mut resp = LlmResponse::new(recorded_result, TokenUsage::default());
                resp.chunk_boundaries = replayed_chunk_boundaries;
                // It cost the recorded run nothing, so a budget that run
                // stayed within is not passed by its replay.
                resp.from_cache = from_cache;
                Ok(resp)
            }
            ReplayMode::Differential { .. } => {
                let live = llms.call(&live_req).await?;
                // The live answer is compared, and kept in the report, in
                // the form the record holds it: an answer that quotes a
                // secret matches a record with `<redacted>` there, and no
                // divergence carries the secret. The program still gets
                // the live answer as it came.
                let live_as_recorded = self.redaction.redact_within_value(live.value.clone());
                if live_as_recorded != recorded_result {
                    self.record_llm_divergence(LlmDivergence {
                        step: result_step,
                        prompt: prompt.to_string(),
                        recorded: recorded_result,
                        live: live_as_recorded,
                    });
                }
                Ok(live)
            }
            ReplayMode::Mutation(_) => {
                self.scrubbed_results.warn_if_redacted("prompt", prompt, &recorded_result);
                Ok(LlmResponse::new(recorded_result, TokenUsage::default()))
            }
        }
    }

    pub fn replay_approval(
        &self,
        label: &str,
        args: &[serde_json::Value],
    ) -> Result<ReplayApprovalOutcome, RuntimeError> {
        self.refuse_a_name_two_imports_shared(label)?;
        let args = self.redaction.recorded_args(args);
        let args: &[serde_json::Value] = &args;
        let mut cursor = self.cursor.lock().unwrap();
        match &self.mode {
            ReplayMode::Substitute => {
                cursor
                    .expect_next(
                        &self.events,
                        |event| {
                            matches!(
                                event,
                                TraceEvent::ApprovalRequest {
                                    label: expected_label,
                                    args: expected_args,
                                    ..
                                } if expected_label == label && expected_args == args
                            )
                        },
                        "approval_request",
                        format!(
                            "label={label} args={}",
                            serde_json::Value::Array(args.to_vec())
                        ),
                    )
                    .map_err(RuntimeError::ReplayDivergence)?;
            }
            ReplayMode::Differential { .. } => {
                let step = display_step(cursor.next_event_step(&self.events));
                match cursor.next_event(&self.events) {
                    TraceEvent::ApprovalRequest {
                        label: expected_label,
                        args: expected_args,
                        ..
                    } => {
                        if expected_label != label || expected_args != args {
                            self.record_substitution_divergence(SubstitutionDivergence {
                                step,
                                expected: TraceEvent::ApprovalRequest {
                                    ts_ms: 0,
                                    run_id: String::new(),
                                    label: expected_label,
                                    args: expected_args,
                                },
                                got_kind: "approval_request".into(),
                                got_description: format!(
                                    "label={label} args={}",
                                    serde_json::Value::Array(args.to_vec())
                                ),
                            });
                        }
                    }
                    other => {
                        return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                            step: cursor.current_step() - 1,
                            expected: other,
                            got_kind: "approval_request",
                            got_description: format!(
                                "label={label} args={}",
                                serde_json::Value::Array(args.to_vec())
                            ),
                        }));
                    }
                }
            }
            ReplayMode::Mutation(mutation) => {
                let step = mutation.next_step();
                let recorded_call = if step < mutation.step_1based {
                    cursor
                        .expect_next(
                            &self.events,
                            |event| {
                                matches!(
                                    event,
                                    TraceEvent::ApprovalRequest {
                                        label: expected_label,
                                        args: expected_args,
                                        ..
                                    } if expected_label == label && expected_args == args
                                )
                            },
                            "approval_request",
                            format!(
                                "label={label} args={}",
                                serde_json::Value::Array(args.to_vec())
                            ),
                        )
                        .map_err(RuntimeError::ReplayDivergence)?
                } else {
                    let recorded = cursor.next_event(&self.events);
                    if !matches!(
                        &recorded,
                        TraceEvent::ApprovalRequest {
                            label: expected_label,
                            args: expected_args,
                            ..
                        } if expected_label == label && expected_args == args
                    ) {
                        self.record_mutation_divergence(MutationDivergence {
                            step,
                            kind: "approval_request".into(),
                            recorded: event_to_json(&recorded),
                            got: serde_json::json!({
                                "label": label,
                                "args": args,
                            }),
                        });
                    }
                    recorded
                };
                let recorded_result = next_approval_outcome_event(&mut cursor, &self.events);
                if step == mutation.step_1based {
                    return mutated_approval_result(mutation, &recorded_call, recorded_result);
                }
                return replayed_approval_result(label, recorded_result);
            }
        }
        replayed_approval_result(
            label,
            next_approval_outcome_event(&mut cursor, &self.events),
        )
    }

    pub fn replay_rollout_sample(&self) -> Result<u64, RuntimeError> {
        let mut cursor = self.cursor.lock().unwrap();
        match cursor
            .expect_next(
                &self.events,
                |event| {
                    matches!(
                        event,
                        TraceEvent::SeedRead { purpose, .. } if purpose == "rollout_cohort"
                    )
                },
                "seed_read",
                "purpose=rollout_cohort".into(),
            )
            .map_err(RuntimeError::ReplayDivergence)?
        {
            TraceEvent::SeedRead { value, .. } => Ok(value),
            other => Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                step: cursor.current_step(),
                expected: other,
                got_kind: "seed_read",
                got_description: "purpose=rollout_cohort".into(),
            })),
        }
    }

    fn record_llm_divergence(&self, divergence: LlmDivergence) {
        if let ReplayMode::Differential { report, .. } = &self.mode {
            report.lock().unwrap().llm_divergences.push(divergence);
        }
    }

    fn record_substitution_divergence(&self, divergence: SubstitutionDivergence) {
        if let ReplayMode::Differential { report, .. } = &self.mode {
            report
                .lock()
                .unwrap()
                .substitution_divergences
                .push(divergence);
        }
    }

    fn record_run_completion_divergence(&self, divergence: RunCompletionDivergence) {
        if let ReplayMode::Differential { report, .. } = &self.mode {
            report.lock().unwrap().run_completion_divergence = Some(divergence);
        }
    }

    fn record_mutation_divergence(&self, divergence: MutationDivergence) {
        if let ReplayMode::Mutation(mutation) = &self.mode {
            mutation.report.lock().unwrap().divergences.push(divergence);
        }
    }

    fn record_mutation_run_completion_divergence(&self, divergence: RunCompletionDivergence) {
        if let ReplayMode::Mutation(mutation) = &self.mode {
            mutation.report.lock().unwrap().run_completion_divergence = Some(divergence);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ReplaySource, SubstitutionDivergence};
    use corvid_trace_schema::{write_events_to_path, TraceEvent, SCHEMA_VERSION, WRITER_NATIVE};

    /// The tier that wrote a trace never changes whether it loads for
    /// replay (native dispatch N5): the same events load, or fail to
    /// load, the same way under either writer.
    #[test]
    fn the_writer_of_a_trace_never_decides_whether_it_replays() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = |writer: &str| {
            let path = dir.path().join(format!("{writer}.jsonl"));
            write_events_to_path(
                &path,
                &[
                    TraceEvent::SchemaHeader {
                        version: SCHEMA_VERSION,
                        writer: writer.into(),
                        commit_sha: None,
                        source_path: None,
                        tzdb_version: None,
                        ts_ms: 0,
                        run_id: "r".into(),
                    },
                    TraceEvent::SeedRead { ts_ms: 0, run_id: "r".into(), purpose: "rollout_default_seed".into(), value: 7 },
                ],
            )
            .unwrap();
            ReplaySource::from_path(&path).err().map(|error| error.to_string().replace(writer, "<writer>"))
        };
        assert_eq!(outcome(WRITER_NATIVE), outcome(corvid_trace_schema::WRITER_INTERPRETER));
    }

    #[test]
    fn differential_reports_are_exposed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("interp.jsonl");
        write_events_to_path(
            &path,
            &[
                TraceEvent::SchemaHeader {
                    version: SCHEMA_VERSION,
                    writer: "interpreter".into(),
                    commit_sha: None,
                    source_path: None,
                    tzdb_version: None,
                    ts_ms: 0,
                    run_id: "run".into(),
                },
                TraceEvent::SeedRead {
                    ts_ms: 0,
                    run_id: "run".into(),
                    purpose: "rollout_default_seed".into(),
                    value: 1,
                },
                TraceEvent::RunStarted {
                    ts_ms: 0,
                    run_id: "run".into(),
                    agent: "main".into(),
                    args: vec![],
                },
                TraceEvent::RunCompleted {
                    ts_ms: 0,
                    run_id: "run".into(),
                    ok: true,
                    result: None,
                    error: None,
                },
            ],
        )
        .unwrap();
        let replay =
            ReplaySource::from_path_with_model(&path, "mock-2").unwrap();
        replay.record_substitution_divergence(SubstitutionDivergence {
            step: 1,
            expected: TraceEvent::RunStarted {
                ts_ms: 0,
                run_id: "run".into(),
                agent: "main".into(),
                args: vec![],
            },
            got_kind: "run_started".into(),
            got_description: "agent=main args=[]".into(),
        });
        assert_eq!(
            replay
                .differential_report()
                .unwrap()
                .substitution_divergences
                .len(),
            1
        );
    }

    #[test]
    fn grounded_llm_call_match_ignores_retrieval_timestamp_drift() {
        let expected_args = vec![serde_json::json!({
            "tag": "grounded",
            "value": "policy",
            "sources": [{"kind": "retrieval", "name": "lookup", "timestamp_ms": 10}]
        })];
        let actual_args = vec![serde_json::json!({
            "tag": "grounded",
            "value": "policy",
            "sources": [{"kind": "retrieval", "name": "lookup", "timestamp_ms": 99}]
        })];
        let event = TraceEvent::LlmCall {
            output_type: None,
            ts_ms: 1,
            run_id: "run".into(),
            prompt: "answer".into(),
            model: None,
            model_version: None,
            rendered: Some("Context: {\"timestamp_ms\":10}".into()),
            args: expected_args,
        sampling: None,
        output_schema: None,
        };
        assert!(ReplaySource::llm_call_matches(
            &event,
            "answer",
            None,
            None,
            "Context: {\"timestamp_ms\":99}",
            &actual_args,
            None
        ));
    }

    /// A function-calling prompt's retry turn recorded with an earlier
    /// release's words for the refusal matches the same turn told in
    /// today's; a turn that retries another reply does not.
    #[test]
    fn a_function_calling_retry_turn_matches_by_its_conversation_not_its_words() {
        let turn = |reply: &str, words: &str| {
            vec![serde_json::json!("order 7"), serde_json::json!({"tools": [], "history": [
                {"role": "assistant", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "lookup", "arguments": "{}"}}]},
                {"role": "tool", "tool_call_id": "c1", "content": "shipped"},
                {"role": "assistant", "content": reply},
                {"role": "user", "content": crate::prompt_repair_feedback(crate::RefusedBy::Judge, words)},
            ]})]
        };
        let recorded = TraceEvent::LlmCall {
            output_type: None,
            ts_ms: 1,
            run_id: "run".into(),
            prompt: "triage".into(),
            model: None,
            model_version: None,
            rendered: Some("Triage order 7".into()),
            args: turn("draft", "score 0.10 is below min 0.5"),
            sampling: None,
            output_schema: None,
        };
        let live = |args: &[serde_json::Value]| ReplaySource::llm_call_matches(&recorded, "triage", None, None, "Triage order 7", args, None);
        assert!(live(&turn("draft", "the score 0.10 is under the floor 0.5")));
        assert!(!live(&turn("another draft", "score 0.10 is below min 0.5")));
    }

    fn recorded_call(rendered: &str) -> TraceEvent {
        TraceEvent::LlmCall {
            output_type: None,
            ts_ms: 1,
            run_id: "run".into(),
            prompt: "guess".into(),
            model: None,
            model_version: None,
            rendered: Some(rendered.into()),
            args: vec![serde_json::json!("the oldest")],
            sampling: None,
            output_schema: None,
        }
    }

    fn matches_recorded(recorded: &str, live: &str) -> bool {
        ReplaySource::llm_call_matches(&recorded_call(recorded), "guess", None, None, live, &[serde_json::json!("the oldest")], None)
    }

    /// A retry recorded with an earlier release's words for the refusal
    /// matches the same retry told in today's words.
    #[test]
    fn a_repair_retry_matches_by_its_prompt_and_refused_reply_not_its_words() {
        let reply = serde_json::json!({ "name": "Ana", "age": 969 });
        let old = crate::prompt_repair_rendered("Who is \"the oldest\"", &reply, crate::RefusedBy::Type, "prompt `guess`: at `age`: expected a number between 0 and 150, found 969");
        let new = crate::prompt_repair_rendered(
            "Who is \"the oldest\"",
            &reply,
            crate::RefusedBy::Type,
            "prompt `guess`: `age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)",
        );
        assert!(matches_recorded(&old, &new));
        // A prompt's own line endings are allowed for as on any call: a
        // source checked out with CRLF renders its prompt with them, while
        // the retry's fixed text is always written with LF.
        let old_crlf = crate::prompt_repair_rendered("Who is\r\n\"the oldest\"", &reply, crate::RefusedBy::Type, "old words");
        let new_lf = crate::prompt_repair_rendered("Who is\n\"the oldest\"", &reply, crate::RefusedBy::Type, "new words");
        assert!(matches_recorded(&old_crlf, &new_lf));
    }

    /// A retry of another prompt text, or of another refused reply, still
    /// stops the replay, and so does any change to a call that is not a
    /// retry.
    #[test]
    fn a_repair_retry_of_another_prompt_or_reply_and_a_changed_prompt_still_diverge() {
        let reply = serde_json::json!({ "name": "Ana", "age": 969 });
        let recorded = crate::prompt_repair_rendered("Who is \"the oldest\"", &reply, crate::RefusedBy::Type, "old words");
        let other_prompt = crate::prompt_repair_rendered("Who is \"the youngest\"", &reply, crate::RefusedBy::Type, "old words");
        let other_reply = crate::prompt_repair_rendered("Who is \"the oldest\"", &serde_json::json!({ "name": "Ana", "age": 970 }), crate::RefusedBy::Type, "old words");
        assert!(!matches_recorded(&recorded, &other_prompt));
        assert!(!matches_recorded(&recorded, &other_reply));
        assert!(!matches_recorded(&recorded, "Who is \"the oldest\""));
        assert!(!matches_recorded("Who is \"the oldest\"", "Who is \"the youngest\""));
        assert!(matches_recorded("Who is \"the oldest\"", "Who is \"the oldest\""));
    }

    /// A call recorded when an image that may be left out, or a list of
    /// images, was written into the text matches the call that sends it as
    /// pictures. Another image, or other words around it, is another call.
    #[test]
    fn a_call_recorded_with_its_images_as_text_matches_one_that_sends_them() {
        let image = |data: &str| serde_json::json!({ "media_type": "image/png", "data_base64": data });
        let matches = |recorded_arg: serde_json::Value, live_arg: serde_json::Value, live: &str| {
            let recorded = TraceEvent::LlmCall {
                output_type: None,
                ts_ms: 1,
                run_id: "run".into(),
                prompt: "look".into(),
                model: None,
                model_version: None,
                rendered: Some(format!("Look at {recorded_arg}.")),
                args: vec![recorded_arg],
                sampling: None,
                output_schema: None,
            };
            ReplaySource::llm_call_matches(&recorded, "look", None, None, live, &[live_arg], None)
        };
        let two = serde_json::json!([image("AAAA"), image("BBBB")]);
        assert!(matches(image("AAAA"), image("AAAA"), "[user] Look at [image]."), "the first request is a user's message");
        assert!(matches(image("AAAA"), image("AAAA"), "Look at [image]."), "a repair's retry is its bare text");
        assert!(matches(two.clone(), two.clone(), "Look at [image], [image]."));
        assert!(!matches(image("AAAA"), image("BBBB"), "Look at [image]."), "another picture");
        assert!(!matches(image("AAAA"), image("AAAA"), "Study [image]."), "other words");
        assert!(!matches(serde_json::json!("AAAA"), serde_json::json!("AAAA"), "Look at [image]."), "text is not an image");
    }

    /// A made-up secret, set in the environment by the tests that use it.
    /// Its name and value are this module's own, so no other test that
    /// reads the environment meets it.
    const OLD_TRACE_SECRET_VAR: &str = "CORVID_REPLAY_OLD_TRACE_API_KEY";
    const OLD_TRACE_SECRET: &str = "fake-old-trace-secret-123";

    /// A trace as a release before every trace was redacted wrote it: the
    /// secret left as it is in the run's argument, a tool's argument, the
    /// tool's result and the run's result.
    fn write_trace_with_raw_secret(path: &std::path::Path, recorded_tool_arg: &str) {
        let run = || "run".to_string();
        write_events_to_path(
            path,
            &[
                TraceEvent::SchemaHeader {
                    version: SCHEMA_VERSION,
                    writer: corvid_trace_schema::WRITER_INTERPRETER.into(),
                    commit_sha: None,
                    source_path: None,
                    tzdb_version: None,
                    ts_ms: 0,
                    run_id: run(),
                },
                TraceEvent::SeedRead { ts_ms: 0, run_id: run(), purpose: "rollout_default_seed".into(), value: 1 },
                TraceEvent::RunStarted {
                    ts_ms: 0,
                    run_id: run(),
                    agent: "main".into(),
                    args: vec![serde_json::json!(OLD_TRACE_SECRET)],
                },
                TraceEvent::ToolCall {
                    ts_ms: 0,
                    run_id: run(),
                    tool: "fetch".into(),
                    args: vec![serde_json::json!(recorded_tool_arg)],
                },
                TraceEvent::ToolResult {
                    ts_ms: 0,
                    run_id: run(),
                    tool: "fetch".into(),
                    result: serde_json::json!({ "echo": format!("you sent {OLD_TRACE_SECRET}") }),
                },
                TraceEvent::RunCompleted {
                    ts_ms: 0,
                    run_id: run(),
                    ok: true,
                    result: Some(serde_json::json!(format!("done with {OLD_TRACE_SECRET}"))),
                    error: None,
                },
            ],
        )
        .unwrap();
    }

    fn with_old_trace_secret_set<T>(body: impl FnOnce() -> T) -> T {
        // The tests that set the variable take turns, so one never removes
        // it while another reads it.
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        std::env::set_var(OLD_TRACE_SECRET_VAR, OLD_TRACE_SECRET);
        let outcome = body();
        std::env::remove_var(OLD_TRACE_SECRET_VAR);
        outcome
    }

    /// A trace written by an earlier release, holding the secret as it is,
    /// replays with that secret in the environment: the live call is
    /// redacted before it is compared, and so is the record, so the two
    /// still match. The tool's result is served as a trace written today
    /// would hold it.
    #[test]
    fn a_trace_written_before_redaction_replays_with_the_secret_set() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.jsonl");
        let bearer = format!("Bearer {OLD_TRACE_SECRET}");
        write_trace_with_raw_secret(&path, &bearer);
        with_old_trace_secret_set(|| {
            let replay = ReplaySource::from_path(&path).unwrap();
            replay.prepare_run("main", &[serde_json::json!(OLD_TRACE_SECRET)]).unwrap();
            let served = replay.replay_tool_call("fetch", &[serde_json::json!(bearer)]).unwrap();
            assert_eq!(served, serde_json::json!({ "echo": "you sent <redacted>" }));
            replay
                .complete_run(true, Some(&serde_json::json!(format!("done with {OLD_TRACE_SECRET}"))), None)
                .unwrap();
        });
    }

    /// A served tool result whose secret the trace replaced differs from
    /// what the live run received, so replay says so once, naming the
    /// tool, and the warning never holds the secret. Both a trace written
    /// today (the secret already `<redacted>` on disk) and one written by
    /// an earlier release (the secret replaced when it is loaded) warn.
    #[test]
    fn a_served_result_whose_secret_was_replaced_warns_naming_the_tool() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.jsonl");
        let bearer = format!("Bearer {OLD_TRACE_SECRET}");
        write_trace_with_raw_secret(&old, &bearer);
        let today = dir.path().join("today.jsonl");
        let mut redaction = crate::redact::RedactionSet::empty();
        redaction.add(OLD_TRACE_SECRET);
        let events = corvid_trace_schema::read_events_from_path(&old).unwrap();
        let events: Vec<TraceEvent> = events.into_iter().map(|event| redaction.redact_event(event)).collect();
        write_events_to_path(&today, &events).unwrap();
        let on_disk = std::fs::read_to_string(&today).unwrap();
        assert!(!on_disk.contains(OLD_TRACE_SECRET), "the trace written today holds the secret");

        for path in [&old, &today] {
            let warnings = with_old_trace_secret_set(|| {
                let replay = ReplaySource::from_path(path).unwrap();
                replay.prepare_run("main", &[serde_json::json!(OLD_TRACE_SECRET)]).unwrap();
                replay.replay_tool_call("fetch", &[serde_json::json!(bearer)]).unwrap();
                replay.secret_scrub_warnings()
            });
            assert_eq!(warnings.len(), 1, "one warning for the one served result");
            assert!(warnings[0].contains("tool `fetch`"), "the warning names the tool");
            assert!(warnings[0].contains("can differ"), "the warning says the replay can differ");
            assert!(
                warnings.iter().all(|warning| !warning.contains(OLD_TRACE_SECRET)),
                "a warning printed the secret"
            );
        }
    }

    /// A served result that held no secret gives no warning.
    #[test]
    fn a_served_result_without_a_secret_does_not_warn() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plain.jsonl");
        write_trace_with_raw_secret(&path, "Bearer public-value");
        let events: Vec<TraceEvent> = corvid_trace_schema::read_events_from_path(&path)
            .unwrap()
            .into_iter()
            .map(|event| match event {
                TraceEvent::ToolResult { ts_ms, run_id, tool, .. } => {
                    TraceEvent::ToolResult { ts_ms, run_id, tool, result: serde_json::json!({ "echo": "you sent nothing" }) }
                }
                other => other,
            })
            .collect();
        write_events_to_path(&path, &events).unwrap();
        let warnings = with_old_trace_secret_set(|| {
            let replay = ReplaySource::from_path(&path).unwrap();
            replay.prepare_run("main", &[serde_json::json!(OLD_TRACE_SECRET)]).unwrap();
            let served = replay.replay_tool_call("fetch", &[serde_json::json!("Bearer public-value")]).unwrap();
            assert_eq!(served, serde_json::json!({ "echo": "you sent nothing" }));
            replay.secret_scrub_warnings()
        });
        assert!(warnings.is_empty(), "a result without a secret gives no warning");
    }

    /// Redacting the record does not loosen the comparison: a recorded
    /// argument that differs from the live one still stops the replay, and
    /// the message names neither side's secret.
    #[test]
    fn a_trace_written_before_redaction_still_diverges_on_a_different_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.jsonl");
        write_trace_with_raw_secret(&path, &format!("Bearer {OLD_TRACE_SECRET}"));
        let message = with_old_trace_secret_set(|| {
            let replay = ReplaySource::from_path(&path).unwrap();
            replay.prepare_run("main", &[serde_json::json!(OLD_TRACE_SECRET)]).unwrap();
            replay
                .replay_tool_call("fetch", &[serde_json::json!(format!("Basic {OLD_TRACE_SECRET}"))])
                .expect_err("a different argument diverges")
                .to_string()
        });
        assert!(message.contains("Bearer <redacted>"), "the record is shown redacted");
        assert!(message.contains("Basic <redacted>"), "the live call is shown redacted");
        assert!(!message.contains(OLD_TRACE_SECRET), "a divergence message printed the secret");
    }
}

/// Whether a run ended with the same failure it was recorded with. A
/// record written by an earlier release carries the failure's place as
/// `[141..149] ` before its words; that place moves whenever the source is
/// edited, and the words are what the run said, so the place is left out
/// on both sides.
fn same_error(recorded: Option<&str>, live: Option<&str>) -> bool {
    recorded.map(crate::source_position::without_position) == live.map(crate::source_position::without_position)
}

/// A tool call's recorded result: the next event, or for a streamed call
/// the first `tool_result` of that tool ahead, past the events of the loop
/// that read the stream. A trace that ends first reads as its end, which
/// the caller reports as a divergence.
fn tool_result(cursor: &mut cursor::TraceCursor, events: &[TraceEvent], tool: &str, streamed: bool) -> TraceEvent {
    if !streamed {
        return cursor.next_event(events);
    }
    cursor
        .take_ahead(events, |event| matches!(event, TraceEvent::ToolResult { tool: recorded, .. } if recorded == tool))
        .unwrap_or_else(|| TraceEvent::RunCompleted {
            ts_ms: 0,
            run_id: "<eof>".into(),
            ok: false,
            result: None,
            error: Some(format!("the trace holds no result for the stream `{tool}`")),
        })
}
