//! Job executor that drives durable-queue jobs against a real `Runtime`.
//!
//! Slices `35V2-P38-C-1` and `35V2-P38-C-2` — the cross-layer bridge that
//! lets the multi-worker `WorkerPool` (shipped in slice 38K) execute
//! agent bodies instead of the no-op default, plus per-job JSONL trace
//! emission for `@replayable` agents (gated on `IrAgent.is_replayable`).
//! Production-mode `corvid jobs run --source <path>.cor` compiles the
//! source through the normal driver pipeline, constructs a
//! `DefaultJobRuntimeExecutor` over the resulting `IrFile`, and wires it
//! into the pool via `into_pool_executor`. Test executors and
//! single-task per-pool deployments can implement [`JobRuntimeExecutor`]
//! directly and reuse the same adapter.
//!
//! Trace path policy: a `@replayable` job persists its JSONL trace to
//! `<trace_dir>/<job_id>.jsonl`, where `trace_dir` is configurable via
//! [`DefaultJobRuntimeExecutor::with_trace_dir`] and defaults to
//! `target/trace/jobs`. Non-`@replayable` jobs emit no per-job trace
//! file (they still emit to the runtime's shared tracer if one is
//! attached). What the environment asks for comes first, as on every
//! command (`corvid_runtime::trace_switch`): recording off records no job,
//! and a file it names records every one. `QueueJob.replay_key` is operator-provided metadata at
//! enqueue time and is NOT mutated by the executor — the trace path is
//! always derivable from `job_id`.
//!
//! Sub-slice C-3 will extend this surface with replay-mode dispatch
//! (read the trace, drive the executor with quarantined adapters); C-1
//! and C-2 ship the *live*-mode execution + recording path only.

use corvid_ir::{IrFile, IrType};
use corvid_resolve::DefId;
use corvid_runtime::queue::QueueJob;
use corvid_runtime::trace_switch::Recording;
use corvid_runtime::worker_pool::{JobExecutor, JobOutcome};
use corvid_runtime::{Runtime, RuntimeError};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::runtime::Handle;

use crate::public_json::{decode_public_json, encode_public_json};
use corvid_public_json::UnknownFields;
use corvid_runtime::job_arguments;
use crate::interp::run_this_agent;

/// Executes one leased `QueueJob` against a Runtime. Implementors translate
/// a job (task name + payload) into a [`JobOutcome`] the pool consumes to
/// finalise the job state.
///
/// The trait is sync. Async work (LLM calls, HTTP, store IO) happens behind
/// `Handle::block_on` inside the implementor — the surrounding
/// `WorkerPool` runs the executor on `tokio::task::spawn_blocking`, so the
/// blocking call is on a worker thread rather than a reactor thread.
pub trait JobRuntimeExecutor: Send + Sync {
    fn execute(&self, runtime: &Runtime, job: &QueueJob) -> Result<JobOutcome, RuntimeError>;
}

/// Default executor: resolves an agent by name from a compiled [`IrFile`]
/// and runs it through the interpreter against the supplied `Runtime`.
///
/// Resolution rules:
/// - `job.task` not declared in the IR → [`JobOutcome::Skip`], as a
///   compiled job runner answers it. The worker pool fails such a job for
///   good, dead-lettered with a reason naming the task and the commands
///   that requeue or cancel it (`corvid_runtime::job_arguments::task_not_declared`):
///   no attempt can run it, so it is never retried.
/// - Payload is not a JSON array (after unwrapping the schedule-fire
///   envelope for cron-fired jobs) → [`JobOutcome::Failure`] with kind
///   `PayloadShape`. Retry/backoff follows the queue's normal policy.
/// - Payload arity does not match the agent's params → [`JobOutcome::Failure`]
///   with kind `PayloadArity`.
/// - An argument is not a value of its parameter's type, read by the
///   public JSON mapping with unknown keys refused, as a compiled job
///   runner reads it → [`JobOutcome::Failure`] with kind `PayloadType`.
/// - Agent body executes and the interpreter returns an error →
///   [`JobOutcome::Failure`] with kind `AgentInterpreter`.
/// - Success → [`JobOutcome::Success`] with `output_fingerprint` =
///   `sha256:<hex>` of the result's public JSON, as a compiled job runner
///   writes it (`corvid_runtime::job_arguments::succeeded_with`), and `output_kind` = the JSON shape
///   label (operator-visible metadata only; the canonical replay
///   comparison happens through Phase 21's `TraceEvent::RunCompleted`).
pub struct DefaultJobRuntimeExecutor {
    ir: Arc<IrFile>,
    trace_dir: PathBuf,
    /// Slice 52h-2: the durable queue this executor runs against. When
    /// present, each agent run is bound to its job via
    /// `Runtime::with_durable_job`, so a verified provider protocol
    /// invoked inside the run can persist its intent and resume after a
    /// restart. `None` keeps the pre-52h behaviour (protocol operations
    /// then refuse at their call site, which is the honest failure).
    queue: Option<Arc<corvid_runtime::DurableQueueRuntime>>,
    /// How each per-job trace names the program it is a run of, so
    /// `corvid replay <trace>` finds the program without being told.
    trace_source: Option<String>,
}

impl DefaultJobRuntimeExecutor {
    pub fn new(ir: Arc<IrFile>) -> Self {
        Self {
            ir,
            trace_dir: PathBuf::from("target/trace/jobs"),
            queue: None,
            trace_source: None,
        }
    }

    /// Bind the durable queue so protocol intents recorded during a job
    /// run land on that job's checkpoints (slice 52h-2).
    pub fn with_durable_queue(
        mut self,
        queue: Arc<corvid_runtime::DurableQueueRuntime>,
    ) -> Self {
        self.queue = Some(queue);
        self
    }

    /// Override the directory where `@replayable` jobs persist their
    /// per-job JSONL traces. The trace file always lands at
    /// `<trace_dir>/<job_id>.jsonl`. Tests typically point this at a
    /// `tempfile::tempdir()` to avoid polluting `target/`.
    pub fn with_trace_dir(mut self, dir: PathBuf) -> Self {
        self.trace_dir = dir;
        self
    }

    /// Name the program in each per-job trace's header: the way from the
    /// trace directory to the source, as `corvid_driver::source_for_trace`
    /// writes it, which a compiled job runner's trace names alike.
    pub fn with_trace_source(mut self, source: Option<String>) -> Self {
        self.trace_source = source;
        self
    }

    pub fn ir(&self) -> &IrFile {
        &self.ir
    }

    pub fn trace_dir(&self) -> &std::path::Path {
        &self.trace_dir
    }
}

impl JobRuntimeExecutor for DefaultJobRuntimeExecutor {
    fn execute(&self, runtime: &Runtime, job: &QueueJob) -> Result<JobOutcome, RuntimeError> {
        // The agent the task names by its job name, which carries an
        // imported agent's module: the rule a built job runner follows.
        let agent = match self.ir.agent_for_job(&job.task) {
            Ok(agent) => agent,
            Err(target) => return Ok(job_arguments::no_one_agent(&job.task, target)),
        };
        if self.ir.actions.iter().any(|action| action.agent == agent.id) {
            return Ok(job_arguments::action_body_refused(&agent.name));
        }
        let payload_items = match job_arguments::job_arguments(&job.payload) {
            Ok(items) => items,
            Err(refused) => return Ok(refused),
        };
        if payload_items.len() != agent.params.len() {
            return Ok(job_arguments::arity_refused(&agent.name, agent.params.len(), payload_items.len()));
        }

        // Each argument is read by the public JSON mapping, strictly, as a
        // compiled job runner reads it: an unknown key is refused, never
        // ignored.
        let types_by_id: HashMap<DefId, &IrType> = self.ir.types.iter().map(|t| (t.id, t)).collect();
        let mut args = Vec::with_capacity(agent.params.len());
        for (param, raw) in agent.params.iter().zip(payload_items) {
            match decode_public_json(raw, &param.ty, &types_by_id, UnknownFields::Reject) {
                Ok(value) => args.push(value),
                Err(error) => return Ok(job_arguments::argument_refused(&agent.name, &param.name, &error.message())),
            }
        }
        self.run_found_job_agent(runtime, job, agent, args)
    }
}

impl DefaultJobRuntimeExecutor {
    /// Run `agent_name` with arguments already decoded, as `job`: its
    /// per-job trace for a `@replayable` agent, its binding to the durable
    /// job, and the outcome the pool records. The action path (B10-4b)
    /// decodes an action's input its own way, then runs it through here.
    pub fn run_job_agent(
        &self,
        runtime: &Runtime,
        job: &QueueJob,
        agent_name: &str,
        args: Vec<crate::value::Value>,
    ) -> Result<JobOutcome, RuntimeError> {
        let agent = match self.ir.agent_for_job(agent_name) {
            Ok(agent) => agent,
            Err(target) => return Ok(job_arguments::no_one_agent(agent_name, target)),
        };
        self.run_found_job_agent(runtime, job, agent, args)
    }

    fn run_found_job_agent(
        &self,
        runtime: &Runtime,
        job: &QueueJob,
        agent: &corvid_ir::IrAgent,
        args: Vec<crate::value::Value>,
    ) -> Result<JobOutcome, RuntimeError> {
        // For `@replayable` agents (slice C-2), open a per-job JSONL
        // tracer at `<trace_dir>/<job_id>.jsonl` and swap it into the
        // runtime. The interpreter's `RunStarted` / `ToolCall` /
        // `LlmCall` / `ApprovalDecision` / `RunCompleted` emits then
        // land in the per-job file instead of (or alongside) the
        // runtime's shared tracer. Non-`@replayable` agents skip this
        // step and use the supplied runtime verbatim.
        //
        // What the environment asks for wins, as a compiled job runner
        // reads it: with recording off no job is recorded, and a file it
        // names holds every job, replayable or not. The tracer makes its
        // own directory, and swallows a failure to (the tracing module's
        // "broken tracer must never crash an agent" rule).
        let recording = Recording::from_environment().map_err(RuntimeError::Other)?;
        let job_runtime = if agent.is_replayable || recording != Recording::AsUsual {
            runtime.with_tracer_naming_source(recording.tracer(&self.trace_dir, &job.id), self.trace_source.clone())
        } else {
            runtime.clone()
        };

        // Slice 52h-2: bind this run to its durable job so a verified
        // provider protocol invoked inside the agent records its intent
        // and every transition as THIS job's checkpoints — which is what
        // lets a restart resume the protocol instead of re-submitting.
        let job_runtime = match &self.queue {
            Some(queue) => job_runtime.with_durable_job(queue.clone(), job.id.clone()),
            None => job_runtime,
        };

        // Drive the async interpreter from a sync executor closure. The
        // surrounding `WorkerPool` calls us under
        // `tokio::task::spawn_blocking`, so we are on a blocking worker
        // thread — `Handle::current().block_on` is safe and does not
        // deadlock the reactor.
        let handle = Handle::current();
        let ir = self.ir.clone();
        // The run is raced against its worker losing the job's lease
        // (`corvid_runtime::held_lease`): the job is then another worker's,
        // so this run stops at its next step and nothing is recorded.
        let interp_result = handle.block_on(async move {
            tokio::select! {
                result = run_this_agent(ir.as_ref(), agent, args, &job_runtime) => Some(result),
                _ = job_runtime.job_lease_lost() => None,
            }
        });
        let Some(interp_result) = interp_result else {
            return Err(RuntimeError::Other(format!("the worker no longer holds job `{}`, so its run stopped", job.id)));
        };

        match interp_result {
            Ok(value) => {
                // The result's public JSON, as a compiled job runner writes it.
                let types_by_id: HashMap<DefId, &IrType> = self.ir.types.iter().map(|t| (t.id, t)).collect();
                let output = encode_public_json(&value, &agent.return_ty, &types_by_id)
                    .map_err(|err| RuntimeError::Other(format!("the job's result has no public JSON form: {err}")))?;
                Ok(job_arguments::succeeded_with(&output))
            }
            // The job waits for something outside the program, such as a
            // provider's batch (batch requests BR-2): released, not failed.
            Err(crate::errors::InterpError { kind: crate::errors::InterpErrorKind::Runtime(RuntimeError::JobWaiting { until_ms, reason }), .. }) => {
                Ok(JobOutcome::Wait { until_ms, reason })
            }
            Err(err) => Ok(JobOutcome::Failure {
                failure_kind: "AgentInterpreter".to_string(),
                failure_fingerprint: err.to_string(),
                base_delay_ms: 1_000,
            }),
        }
    }
}


/// Adapt a [`JobRuntimeExecutor`] into the sync closure shape the
/// `WorkerPool` consumes. The `Runtime` is captured in an `Arc` so the
/// pool's `spawn_blocking` invocations can share one immutable Runtime
/// handle across worker threads. Each job's run is bound to the lease its
/// worker holds (`Runtime::with_job_lease`), so the executor stops the run
/// when the lease is lost.
pub fn into_pool_executor(
    executor: Arc<dyn JobRuntimeExecutor>,
    runtime: Arc<Runtime>,
) -> JobExecutor {
    Arc::new(move |job: &QueueJob, lease: &corvid_runtime::held_lease::LeaseSignal| executor.execute(&runtime.with_job_lease(lease.clone()), job))
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ir::lower;
    use corvid_resolve::resolve;
    use corvid_runtime::approvals::ProgrammaticApprover;
    use corvid_syntax::{lex, parse_file};
    use corvid_types::typecheck;
    use sha2::{Digest, Sha256};

    /// Compile `source` all the way to IR through the workspace's lex →
    /// parse → resolve → typecheck → lower path. Mirrors the pattern in
    /// `corvid-vm/src/tests/mod.rs::ir_of`. Stays inside corvid-vm to
    /// avoid pulling `corvid-driver` (which depends on corvid-vm) and
    /// creating a circular dep.
    fn compile(source: &str) -> IrFile {
        let tokens = lex(source).expect("lex");
        let (file, perr) = parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = resolve(&file);
        assert!(
            resolved.errors.is_empty(),
            "resolve: {:?}",
            resolved.errors
        );
        let checked = typecheck(&file, &resolved);
        assert!(
            checked.errors.is_empty(),
            "typecheck: {:?}",
            checked.errors
        );
        lower(&file, &resolved, &checked)
    }

    fn empty_runtime() -> Runtime {
        Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .build()
    }

    fn fake_job(task: &str, payload: serde_json::Value) -> QueueJob {
        QueueJob {
            id: "job-1".to_string(),
            task: task.to_string(),
            payload,
            input_schema: None,
            status: corvid_runtime::queue::QueueJobStatus::Leased,
            attempts: 0,
            max_retries: 1,
            budget_usd: 0.0,
            effect_summary: None,
            replay_key: None,
            idempotency_key: None,
            output_kind: None,
            output_fingerprint: None,
            failure_kind: None,
            failure_fingerprint: None,
            next_run_ms: None,
            lease_owner: Some("worker-0".to_string()),
            lease_expires_ms: None,
            approval_id: None,
            approval_expires_ms: None,
            approval_reason: None,
            created_ms: 0,
            updated_ms: 0,
        }
    }

    /// B10-4b: an action's body is never run as a plain agent job, so a
    /// payload cannot forge the `Caller` its `requires` is checked against.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn an_actions_body_is_never_run_as_a_plain_agent_job() {
        let ir = Arc::new(compile(
            r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        admin: "cards.delete"

action wipe(card: Int, by: Caller) -> Int requires permission("cards.delete"):
    return card
"#,
        ));
        let agent = ir.actions[0].agent;
        let name = ir.agents.iter().find(|a| a.id == agent).unwrap().name.clone();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let forged = serde_json::json!([1, {"id": "anyone", "tenant": "public", "display_name": "x", "roles": ["admin"], "permissions": ["cards.delete"]}]);
        let job = fake_job(&name, forged);
        let outcome = tokio::task::spawn_blocking(move || executor.execute(&empty_runtime(), &job).unwrap())
            .await
            .unwrap();
        assert!(
            matches!(&outcome, JobOutcome::Failure { failure_kind, .. } if failure_kind == "ActionNotRunAsAgent"),
            "{outcome:?}"
        );
    }

    /// A schedule-fired job arrives wrapped in the schedule-fire
    /// envelope; the executor must unwrap it and execute the agent
    /// with the inner positional args.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn default_executor_unwraps_schedule_fire_envelope() {
        let ir = Arc::new(compile(
            r#"
agent heartbeat(label: String) -> String:
    return label
"#,
        ));
        let runtime = empty_runtime();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let job = fake_job(
            "heartbeat",
            serde_json::json!({
                "schedule_id": "sched_heartbeat_0",
                "scheduled_fire_ms": 1234,
                "payload": ["tick"],
            }),
        );

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        match outcome {
            JobOutcome::Success { .. } => {}
            other => panic!("schedule-fire envelope must unwrap to Success; got {other:?}"),
        }
    }

    /// Positive: an agent with no params + a String return resolves and
    /// executes through the real interpreter, producing a Success outcome
    /// with a stable fingerprint.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn default_executor_runs_zero_arg_agent_to_success() {
        let ir = Arc::new(compile(
            r#"
agent noop() -> String:
    return "ok"
"#,
        ));
        let runtime = empty_runtime();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let job = fake_job("noop", serde_json::json!([]));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        match outcome {
            JobOutcome::Success {
                output_kind,
                output_fingerprint,
            } => {
                assert_eq!(output_kind.as_deref(), Some("string"));
                let fp = output_fingerprint.expect("fingerprint present");
                assert!(fp.starts_with("sha256:"));
                // Stable across runs: `value_to_json("ok")` is the JSON string
                // `"ok"` whose SHA256 is deterministic.
                let mut hasher = Sha256::new();
                hasher.update("\"ok\"".as_bytes());
                let expected = format!("sha256:{:x}", hasher.finalize());
                assert_eq!(fp, expected);
            }
            other => panic!("expected Success, got {other:?}"),
        }
    }

    /// Adversarial: when the job's task does not match any agent in the
    /// compiled IR, the executor answers Skip, as a compiled job runner
    /// does, and the worker pool dead-letters the job with the reason
    /// (`corvid-cli/tests/c1_executor_integration.rs` holds that end).
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn default_executor_skips_unknown_agent() {
        let ir = Arc::new(compile(
            r#"
agent noop() -> String:
    return "ok"
"#,
        ));
        let runtime = empty_runtime();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let job = fake_job("not_declared", serde_json::json!([]));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        assert_eq!(outcome, JobOutcome::Skip);
    }

    /// Adversarial: payload is a JSON object instead of an array. Returns
    /// PayloadShape failure so the queue's retry policy applies.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn default_executor_rejects_non_array_payload() {
        let ir = Arc::new(compile(
            r#"
agent noop() -> String:
    return "ok"
"#,
        ));
        let runtime = empty_runtime();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let job = fake_job("noop", serde_json::json!({"oops": 1}));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        match outcome {
            JobOutcome::Failure {
                failure_kind,
                ..
            } => assert_eq!(failure_kind, "PayloadShape"),
            other => panic!("expected PayloadShape failure, got {other:?}"),
        }
    }

    /// Adversarial: arity mismatch. Agent takes one String, payload is
    /// empty.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn default_executor_rejects_wrong_arity() {
        let ir = Arc::new(compile(
            r#"
agent greet(name: String) -> String:
    return name
"#,
        ));
        let runtime = empty_runtime();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let job = fake_job("greet", serde_json::json!([]));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        match outcome {
            JobOutcome::Failure { failure_kind, .. } => {
                assert_eq!(failure_kind, "PayloadArity");
            }
            other => panic!("expected PayloadArity failure, got {other:?}"),
        }
    }

    /// An argument is read by the public JSON mapping, strictly, as a
    /// compiled job runner reads it: an unknown key and a wrong type are
    /// refused by name, and a record the mapping reads runs.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn an_argument_is_read_by_the_public_mapping_strictly() {
        let ir = Arc::new(compile(
            r#"
type Ticket:
    id: Int
    text: String

agent sort(ticket: Ticket) -> String:
    return ticket.text
"#,
        ));
        let run = |payload: serde_json::Value| {
            let ir = ir.clone();
            async move {
                let executor = DefaultJobRuntimeExecutor::new(ir);
                let job = fake_job("sort", payload);
                tokio::task::spawn_blocking(move || executor.execute(&empty_runtime(), &job)).await.unwrap().unwrap()
            }
        };
        let JobOutcome::Failure { failure_kind, failure_fingerprint, .. } = run(serde_json::json!([{"id": 1, "text": "late", "urgent": true}])).await else {
            panic!("an unknown key is refused")
        };
        assert_eq!(failure_kind, "PayloadType");
        assert!(failure_fingerprint.starts_with("agent `sort` param `ticket`: ") && failure_fingerprint.contains("urgent"), "{failure_fingerprint}");
        let JobOutcome::Failure { failure_kind, .. } = run(serde_json::json!([{"id": "one", "text": "late"}])).await else {
            panic!("a wrong type is refused")
        };
        assert_eq!(failure_kind, "PayloadType");
        let JobOutcome::Success { output_fingerprint, .. } = run(serde_json::json!([{"id": 1, "text": "late"}])).await else {
            panic!("a record the mapping reads runs")
        };
        assert_eq!(output_fingerprint.unwrap(), format!("sha256:{:x}", Sha256::digest(b"\"late\"")));
    }

    /// Slice C-2 positive: a `@replayable` agent's run emits a per-job
    /// JSONL trace at `<trace_dir>/<job_id>.jsonl`. The file exists,
    /// is non-empty, and every line round-trips through
    /// `corvid_trace_schema::TraceEvent` deserialisation.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn replayable_agent_emits_per_job_jsonl_trace() {
        let ir = Arc::new(compile(
            r#"
@replayable
agent noop() -> String:
    return "ok"
"#,
        ));
        let runtime = empty_runtime();
        let trace_dir = tempfile::tempdir().expect("tempdir");
        let executor = DefaultJobRuntimeExecutor::new(ir)
            .with_trace_dir(trace_dir.path().to_path_buf());
        let job = fake_job("noop", serde_json::json!([]));
        let job_id = job.id.clone();
        let trace_path = trace_dir.path().join(format!("{job_id}.jsonl"));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        assert!(matches!(outcome, JobOutcome::Success { .. }));

        let raw = std::fs::read_to_string(&trace_path)
            .unwrap_or_else(|err| panic!("trace at {trace_path:?} must exist: {err}"));
        assert!(!raw.is_empty(), "trace file should not be empty");
        let mut event_count = 0;
        for line in raw.lines() {
            if line.is_empty() {
                continue;
            }
            let event: corvid_trace_schema::TraceEvent = serde_json::from_str(line)
                .unwrap_or_else(|err| panic!("trace line failed to deserialise: {err}\n{line}"));
            event_count += 1;
            // Sanity: at least the schema header + RunStarted +
            // RunCompleted should appear.
            let _ = event;
        }
        assert!(
            event_count >= 3,
            "trace should contain ≥3 events (header + start + completed), got {event_count}"
        );
    }

    /// Slice C-2 adversarial: a non-`@replayable` agent does NOT emit
    /// a per-job trace file. The opposite test of the positive case —
    /// gates the executor on the IR-level attribute.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn non_replayable_agent_emits_no_per_job_trace() {
        let ir = Arc::new(compile(
            r#"
agent noop() -> String:
    return "ok"
"#,
        ));
        let runtime = empty_runtime();
        let trace_dir = tempfile::tempdir().expect("tempdir");
        let executor = DefaultJobRuntimeExecutor::new(ir)
            .with_trace_dir(trace_dir.path().to_path_buf());
        let job = fake_job("noop", serde_json::json!([]));
        let job_id = job.id.clone();
        let trace_path = trace_dir.path().join(format!("{job_id}.jsonl"));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        assert!(matches!(outcome, JobOutcome::Success { .. }));
        assert!(
            !trace_path.exists(),
            "non-@replayable agent must not write {trace_path:?}"
        );
    }

    /// Positive: agent with a String param resolves, binds, returns the
    /// input.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn default_executor_runs_string_arg_agent() {
        let ir = Arc::new(compile(
            r#"
agent greet(name: String) -> String:
    return name
"#,
        ));
        let runtime = empty_runtime();
        let executor = DefaultJobRuntimeExecutor::new(ir);
        let job = fake_job("greet", serde_json::json!(["world"]));

        let outcome = tokio::task::spawn_blocking(move || executor.execute(&runtime, &job))
            .await
            .expect("blocking task completed")
            .expect("executor surface ok");
        match outcome {
            JobOutcome::Success {
                output_fingerprint,
                ..
            } => {
                let fp = output_fingerprint.expect("fingerprint present");
                let mut hasher = Sha256::new();
                hasher.update("\"world\"".as_bytes());
                let expected = format!("sha256:{:x}", hasher.finalize());
                assert_eq!(fp, expected);
            }
            other => panic!("expected Success, got {other:?}"),
        }
    }
}
