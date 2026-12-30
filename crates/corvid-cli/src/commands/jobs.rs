//! `corvid jobs` CLI dispatch — slice 38 / durable jobs surface,
//! decomposed in Phase 20j-A1.
//!
//! Houses every `cmd_jobs_*` dispatch arm: lifecycle
//! (enqueue / run / inspect / retry / cancel / pause / resume /
//! drain / export-trace), durable approvals (wait / decide /
//! audit), loop limits + heartbeats + stall checks, dead-letter
//! queue, schedule manifest CRUD, per-task limit policies, and
//! checkpoint CRUD + resume.
//!
//! All arg-tree types ([`super::cli::jobs`]) and `print_*`
//! formatters ([`super::format`]) are imported from the top-level
//! crate; this module owns the dispatch behaviour only.

use anyhow::{Context, Result};
use corvid_runtime::queue::{DurableQueueRuntime, QueueScheduleManifest};
use std::path::Path;

use crate::cli::jobs::{
    ApprovalDecisionArg, CheckpointKindArg, LimitScopeArg, SchedulePolicyArg, StallActionArg,
};
use crate::format::{
    print_checkpoint_summary, print_job_summary, print_loop_limits, print_loop_usage,
    print_schedule_summary, print_stall_check, print_stall_policy,
};

/// A job's `payload` as it was typed. One that gives a key two values is
/// refused, as a request's body is: the job would run with the last, and
/// its first may be what was meant.
fn payload_json(payload: &str, named: &str) -> Result<serde_json::Value> {
    use corvid_public_json::{action_input_refusals::keys_given_twice, refused_input::Sent, repeated_keys::read_noting_repeats};
    let (json, repeated) = read_noting_repeats(payload.as_bytes()).with_context(|| format!("{named} must be valid JSON"))?;
    match keys_given_twice(&repeated, Sent::ActionJson) {
        // Exits as a payload that is not the action's input does.
        Some(twice) => Err(corvid_driver::refused::refused(format!("the {named} gives a key more than one value: {}", twice.detail()))),
        None => Ok(json),
    }
}

pub(crate) fn cmd_jobs_enqueue(
    state: &Path,
    task: &str,
    payload: &str,
    input_schema: Option<String>,
    max_retries: Option<u64>,
    budget_usd: f64,
    effect_summary: Option<String>,
    replay_key: Option<String>,
    idempotency_key: Option<String>,
    delay_ms: u64,
    source: Option<&Path>,
) -> Result<u8> {
    // The flag, else the agent's declared `@retry`, else no retries.
    let mut declared_retries = None;
    let payload_json = payload_json(payload, "jobs payload")?;
    // With the program, a task that names an action is checked against
    // the action's input now, so a bad job is refused before it is stored
    // rather than failing on a worker later (B10-4b).
    if let Some(source_path) = source {
        let source_text = std::fs::read_to_string(source_path)
            .with_context(|| format!("failed to read job source `{}`", source_path.display()))?;
        let ir = match corvid_driver::compile_to_ir_with_config_at_path(&source_text, source_path, None) {
            Ok(ir) => ir,
            Err(diags) => {
                eprint!("{}", corvid_driver::render_all_pretty(&diags, source_path, &source_text));
                return Ok(1);
            }
        };
        if let Err(refused) = crate::jobs_actions::check_enqueue(&ir, task, &payload_json) {
            eprintln!("error: {refused}");
            return Ok(1);
        }
        declared_retries = declared_retries_for(&ir, task);
    }
    let max_retries = max_retries.or(declared_retries).unwrap_or(0);
    if let Some(parent) = state
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create jobs state dir `{}`", parent.display()))?;
    }
    let queue = DurableQueueRuntime::open(state)?;
    let payload = payload_json;
    let next_run_ms = if delay_ms == 0 {
        None
    } else {
        Some(corvid_runtime::tracing::now_ms().saturating_add(delay_ms))
    };
    let job = queue.enqueue_typed_idempotent(
        task,
        payload,
        input_schema,
        max_retries,
        budget_usd,
        effect_summary,
        replay_key,
        idempotency_key,
        next_run_ms,
    )?;
    println!("corvid jobs enqueue");
    println!("state: {}", state.display());
    print_job_summary(&job);
    Ok(0)
}

/// The retries a job of `task` makes by its agent's `@retry(max_attempts:
/// N)`: N - 1, or none without `@retry`. A task names an agent, or an action,
/// whose `@retry` is its agent's.
fn declared_retries_for(ir: &corvid_ir::IrFile, task: &str) -> Option<u64> {
    let agent = match ir.actions.iter().find(|action| action.name == task) {
        Some(action) => ir.agents.iter().find(|agent| agent.id == action.agent)?,
        None => ir.agent_for_job(task).ok()?,
    };
    Some(agent.retry_max_attempts.map_or(0, |attempts| attempts.saturating_sub(1)))
}

pub(crate) fn cmd_jobs_run_one(
    state: &Path,
    output_kind: Option<String>,
    output_fingerprint: Option<String>,
    fail_kind: Option<String>,
    fail_fingerprint: Option<String>,
    retry_base_ms: u64,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    println!("corvid jobs run-one");
    println!("state: {}", state.display());
    let result = if let Some(kind) = fail_kind {
        queue.run_one_failed(
            kind,
            fail_fingerprint.unwrap_or_else(|| "sha256:redacted-failure".to_string()),
            retry_base_ms,
        )?
    } else {
        queue.run_one_with_output(output_kind, output_fingerprint)?
    };
    match result {
        Some(job) => {
            print_job_summary(&job);
            Ok(0)
        }
        None => {
            println!("job: none");
            Ok(0)
        }
    }
}


/// The worker a pool runs each job with, for `corvid jobs run` and
/// `corvid schedule run` alike: one function, so a scheduled job is the
/// durable job an enqueued one is.
///
/// - The runtime carries what the project's `corvid.toml` declares (the
///   model catalog, `[io]`, `[http]`, the embedder and the MCP servers)
///   and its declared choice of answers, read as `corvid run` reads them.
///   It once set only the file root and HTTP allowlist, so a job's MCP
///   call was refused as "not configured".
/// - Every approval a job reaches is refused, never asked on a terminal.
/// - The executor holds the durable queue, so a job's model and tool
///   calls are journaled (a retry replays them instead of paying again),
///   a `with batch` prompt has a durable job to wait in, and a verified
///   provider protocol persists its transitions as the job's checkpoints.
/// - A job naming an action runs through the action path; every other
///   job runs its agent.
///
/// - A test switch is honoured only by a worker started with
///   `--for-tests` (`for_tests`); any other worker started with one set
///   refuses to start.
///
/// `corvid schedule run` once built its own, with none of these.
pub(crate) async fn job_worker(
    ir: corvid_ir::IrFile,
    source: &str,
    source_path: &Path,
    queue: std::sync::Arc<DurableQueueRuntime>,
    tools_cdylib: Option<&Path>,
    command: &str,
    for_tests: bool,
) -> Result<corvid_runtime::worker_pool::JobExecutor> {
    use corvid_vm::{into_pool_executor, DefaultJobRuntimeExecutor, JobRuntimeExecutor};
    use std::sync::Arc;
    // A worker is a production command, as `corvid serve` is: started with
    // a test switch set and without `--for-tests`, it refuses here, before
    // it runs a job on the interpreter or starts a built job program. With
    // the flag it says which switches are on, once.
    let switches = corvid_runtime::test_switches::decide(&corvid_runtime::test_switches::MadeFor::worker(command, for_tests))
        .map_err(|refusal| corvid_driver::refused::refused(refusal.to_string()))?;
    switches.say_line_once();
    // Whether jobs are recorded, and where: a value the environment gives
    // that asks for nothing known stops the worker before it runs a job.
    let recording = corvid_runtime::trace_switch::Recording::from_environment().map_err(corvid_driver::refused::refused)?;
    // The program's host tools, as `corvid serve` loads them (worker tools
    // WT-1); a declared tool nothing implements fails by name when called.
    let tools = crate::host_tools::worker_tools(source_path, &ir, tools_cdylib, command)?;
    // A job has no person waiting on it: no terminal, and no request whose
    // caller could be asked. So every approval a job reaches is refused, and
    // never waits on the worker's terminal: an untrusted MCP server's call
    // answers the refusal that names the server and `trust = "autonomous"`,
    // and an `approve` is denied. Work that needs a person's yes is an
    // action behind `@approval`, called by that person. For the same reason
    // an `ask` or a `choose` in a job is refused by name, saying to ask in
    // an action or give the job its answer when it is enqueued.
    let builder = corvid_runtime::Runtime::builder()
        .approver(Arc::new(corvid_runtime::approvals::ProgrammaticApprover::always_no()))
        .human_interactor(Arc::new(corvid_runtime::human::NoOneToAsk::Job))
        .tool_registry(tools);
    // What the project's `corvid.toml` says the program may reach (the model
    // catalog, file root, HTTP allowlist, embedder and MCP servers), read by
    // the one step `corvid run` and `corvid serve` read it with.
    let builder = corvid_driver::apply_project_config(builder, source_path)?;
    let answers = corvid_driver::load_recorded_answers(source_path).map_err(anyhow::Error::msg)?;
    let runtime = corvid_driver::apply_model_wiring(builder, answers, &switches).build();
    // A `corvid.toml` whose model catalog cannot be read stops the worker,
    // naming it, as it stops `corvid run`.
    if let Some(error) = runtime.model_catalog_error() {
        anyhow::bail!("{error}");
    }
    let runtime_handle = Arc::new(runtime);
    corvid_driver::tables_at_start::refuse_missing_tables(command, &ir, &runtime_handle, source, source_path).await?;
    let ir = Arc::new(ir);
    // Where the project runs its jobs (native durable jobs ND-3): with
    // `[jobs] run = "native"`, every job that names no action runs in its
    // own process, the program's compiled job runner, built now. A program
    // native code cannot compile is refused here, by name, never run on the
    // interpreter instead.
    let tier = native_jobs_tier(source_path)?;
    // Each `@replayable` agent's job is recorded in its own trace, whose
    // header names the program, on either tier, so `corvid replay <trace>`
    // finds the program without being told.
    let interpreted = DefaultJobRuntimeExecutor::new(ir.clone()).with_durable_queue(queue.clone());
    let trace_dir = std::path::absolute(interpreted.trace_dir()).unwrap_or_else(|_| interpreted.trace_dir().to_path_buf());
    let trace_source = corvid_driver::source_for_trace(source_path, &recording.folder(&trace_dir));
    let interpreted = interpreted.with_trace_source(Some(trace_source.clone()));
    let mut executor = crate::jobs_actions::ActionJobExecutor::new(ir.clone(), interpreted)?;
    match tier {
        corvid_types::JobTier::Interpreter => println!("jobs run: interpreter"),
        corvid_types::JobTier::Native => {
            let Some(database) = queue.database_path() else {
                anyhow::bail!("`[jobs] run = \"native\"` runs each job in its own process, which opens the queue's database; this queue is in memory");
            };
            // A job runner reaches the program's own tools at run time, from
            // the library this worker loads too (worker tools WT-2).
            let needs_tools = corvid_driver::host_tool_names(&ir);
            if !needs_tools.is_empty() && tools_cdylib.is_none() {
                anyhow::bail!(
                    "`[jobs] run = \"native\"`, and `{}` calls tools of its own ({}): start `{command}` with `--with-tools-cdylib <library>` that implements them",
                    source_path.display(),
                    needs_tools.join(", ")
                );
            }
            let runner = build_job_runner(source_path, for_tests)?;
            println!("jobs run: native ({})", runner.display());
            let traces = crate::native_jobs::JobTraces {
                recording,
                dir: trace_dir,
                source: trace_source,
                agents: ir.agents.iter().filter(|agent| agent.is_replayable).map(|agent| agent.name.clone()).collect(),
            };
            let native = crate::native_jobs::NativeJobExecutor::new(runner, &database, tools_cdylib)?.with_traces(traces);
            executor = executor.with_plain_jobs(Arc::new(native));
        }
    }
    let executor: Arc<dyn JobRuntimeExecutor> = Arc::new(executor);
    Ok(into_pool_executor(executor, runtime_handle))
}

/// What a worker says of each job it dead-letters, when it does: the job,
/// its failure kind and the reason, such as a job whose agent the program
/// no longer declares. `corvid jobs run` and `corvid schedule run` both
/// print it, so a job that will not run again is never only a count. Every
/// secret the environment names is replaced in the reason, as the pool
/// replaces it before storing it.
pub(crate) fn dead_letter_lines() -> corvid_runtime::worker_pool::DeadLetterReport {
    let redaction = corvid_runtime::RedactionSet::from_env();
    std::sync::Arc::new(move |job: &corvid_runtime::queue::QueueJob| {
        println!(
            "job {} failed and will not run again ({}): {}",
            job.id,
            job.failure_kind.as_deref().unwrap_or("failed"),
            redaction.redact_within(job.failure_fingerprint.as_deref().unwrap_or(""))
        );
    })
}

/// The last line `corvid jobs run` and `corvid schedule run` print: each
/// count by name. `skipped=` is the old name of `waiting=`, printed with the
/// same number while a script that reads it is given time to move: for at
/// least two releases and six months from 2026-12-26 (`docs/stability.md`,
/// output meant for programs keeps its field names). Then it goes.
/// `lost=` counts the runs a worker stopped because it no longer held the
/// job's lease; nothing was recorded for them, so `total=` leaves them out.
pub(crate) fn result_line(counters: &corvid_runtime::worker_pool::WorkerPoolCounters) -> String {
    format!(
        "result: succeeded={} failed={} waiting={} skipped={} total={} lost={}",
        counters.succeeded(),
        counters.failed(),
        counters.waiting(),
        counters.waiting(),
        counters.total(),
        counters.lost()
    )
}

/// What a worker says of each job it stopped working on because it no
/// longer held the job's lease (`corvid_runtime::held_lease`), when it
/// does. `corvid jobs run` and `corvid schedule run` both print it.
pub(crate) fn lease_lost_lines() -> corvid_runtime::worker_pool::LeaseLostReport {
    std::sync::Arc::new(|job: &str, why: &str| {
        println!("job {job} is no longer this worker's, so its run stopped here and recorded nothing: {why}");
    })
}

pub(crate) fn cmd_jobs_run(
    state: &Path,
    source: Option<&Path>,
    workers: usize,
    lease_ttl_ms: u64,
    idle_poll_ms: u64,
    max_runtime_ms: u64,
    tools_cdylib: Option<&Path>,
    for_tests: bool,
) -> Result<u8> {
    use corvid_driver::compile_to_ir_with_config_at_path;
    use corvid_runtime::worker_pool::WorkerPool;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    let Some(source_path) = source else {
        anyhow::bail!(
            "`corvid jobs run` requires --source <path>.cor.\n\
             This command executes durable jobs against a real Runtime, so it needs\n\
             the compiled source to resolve agent bodies. For test-mode job\n\
             lifecycle without executing agent bodies, use:\n\
             \n    \
             corvid jobs run-one --output-kind <kind> --output-fingerprint <fp>"
        );
    };

    let source_text = std::fs::read_to_string(source_path).with_context(|| {
        format!("failed to read job source `{}`", source_path.display())
    })?;
    let ir = compile_to_ir_with_config_at_path(&source_text, source_path, None)
        .map_err(|diags| {
            let rendered = diags
                .into_iter()
                .map(|d| format!("- {d}"))
                .collect::<Vec<_>>()
                .join("\n");
            anyhow::anyhow!(
                "failed to compile job source `{}`:\n{}",
                source_path.display(),
                rendered
            )
        })?;

    let queue = Arc::new(DurableQueueRuntime::open(state)?);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .thread_stack_size(crate::CLI_STACK_BYTES)
        .enable_all()
        .build()?;
    let job_executor = runtime.block_on(job_worker(ir, &source_text, source_path, queue.clone(), tools_cdylib, "corvid jobs run", for_tests))?;

    let pool = WorkerPool::new(queue.clone(), workers)
        .with_executor(job_executor)
        .with_dead_letter_report(dead_letter_lines())
        .with_lease_lost_report(lease_lost_lines())
        .with_lease_ttl_ms(lease_ttl_ms)
        .with_idle_poll_ms(idle_poll_ms);
    let drain = pool.drain_handle();
    let counters = pool.counters();
    let drain_for_signal = drain.clone();

    println!("corvid jobs run");
    println!("state: {}", state.display());
    println!("source: {}", source_path.display());
    println!("workers: {workers}");
    println!("lease_ttl_ms: {lease_ttl_ms}");
    println!("idle_poll_ms: {idle_poll_ms}");
    if max_runtime_ms > 0 {
        println!("max_runtime_ms: {max_runtime_ms}");
    } else {
        println!("max_runtime_ms: 0 (run until Ctrl-C)");
    }

    runtime.block_on(async move {
        // Best-effort Ctrl-C handler (Unix + Windows): signal
        // drain when received. If signal::ctrl_c is unavailable
        // (e.g. running detached), we still respect
        // max_runtime_ms.
        tokio::spawn(async move {
            if (tokio::signal::ctrl_c().await).is_ok() {
                drain_for_signal.store(true, Ordering::SeqCst);
            }
        });
        let handles = pool.spawn();
        if max_runtime_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(max_runtime_ms)).await;
            drain.store(true, Ordering::SeqCst);
        }
        for h in handles {
            let _ = h.await;
        }
    });

    println!("{}", result_line(&counters));
    Ok(0)
}

pub(crate) fn cmd_jobs_replay(
    source: &Path,
    job_id: &str,
    trace_dir: &Path,
    state: Option<&Path>,
) -> Result<u8> {
    use corvid_driver::replay_job_from_source;

    if let Some(state_path) = state {
        let queue = DurableQueueRuntime::open(state_path).with_context(|| {
            format!(
                "failed to open jobs state file `{}` for the existence check",
                state_path.display()
            )
        })?;
        match queue.get(job_id)? {
            Some(_) => {}
            None => anyhow::bail!(
                "job `{job_id}` not found in queue `{}`. Drop `--state` to replay\n\
                 a trace file directly without the queue-side existence check.",
                state_path.display()
            ),
        }
    }

    // The runtime every replay starts from: the models and recorded
    // answers the job's run could reach.
    let base_builder = corvid_driver::replay_runtime_builder(source)?;
    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .thread_stack_size(crate::CLI_STACK_BYTES)
        .enable_all()
        .build()
        .context("failed to build tokio runtime for job replay")?;
    let outcome = tokio_rt.block_on(replay_job_from_source(
        source, job_id, trace_dir, base_builder,
    ))?;

    println!("corvid jobs replay");
    println!("source: {}", source.display());
    println!("job: {job_id}");
    println!("trace_dir: {}", trace_dir.display());
    println!("agent: {}", outcome.agent_name);
    if let Some(value) = outcome.result_value {
        println!("result: ok");
        let json = corvid_vm::value_to_json(&value);
        let rendered = serde_json::to_string(&json).unwrap_or_else(|_| "<unrenderable>".to_string());
        println!("value: {rendered}");
    }
    if let Some(err) = outcome.result_error {
        println!("result: error");
        println!("error: {err}");
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_inspect(state: &Path, job_id: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let job = queue
        .get(job_id)?
        .with_context(|| format!("job `{job_id}` not found"))?;
    println!("corvid jobs inspect");
    println!("state: {}", state.display());
    print_job_summary(&job);
    if let Some(usage) = queue.loop_usage(job_id)? {
        print_loop_usage(&usage);
    }
    println!("checkpoint_count: {}", queue.list_checkpoints(job_id)?.len());
    println!("audit_event_count: {}", queue.job_audit_events(job_id)?.len());
    Ok(0)
}

pub(crate) fn cmd_jobs_retry(state: &Path, job_id: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let job = queue.retry_job(job_id)?;
    println!("corvid jobs retry");
    println!("state: {}", state.display());
    print_job_summary(&job);
    Ok(0)
}

pub(crate) fn cmd_jobs_cancel(state: &Path, job_id: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let job = queue.cancel(job_id)?;
    println!("corvid jobs cancel");
    println!("state: {}", state.display());
    print_job_summary(&job);
    Ok(0)
}

pub(crate) fn cmd_jobs_pause(state: &Path, reason: Option<&str>) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    queue.set_paused(true, reason)?;
    println!("corvid jobs pause");
    println!("state: {}", state.display());
    println!("paused: true");
    println!("reason: {}", reason.unwrap_or(""));
    Ok(0)
}

pub(crate) fn cmd_jobs_resume(state: &Path) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    queue.set_paused(false, None)?;
    println!("corvid jobs resume");
    println!("state: {}", state.display());
    println!("paused: false");
    Ok(0)
}

pub(crate) fn cmd_jobs_drain(state: &Path, reason: Option<&str>) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let released = queue.drain_active_leases(reason)?;
    println!("corvid jobs drain");
    println!("state: {}", state.display());
    println!("paused: true");
    println!("released_leases: {released}");
    println!("reason: {}", reason.unwrap_or(""));
    Ok(0)
}

pub(crate) fn cmd_jobs_export_trace(state: &Path, job_id: &str, out: Option<&Path>) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let job = queue
        .get(job_id)?
        .with_context(|| format!("job `{job_id}` not found"))?;
    let checkpoints = queue.list_checkpoints(job_id)?;
    let audit = queue.job_audit_events(job_id)?;
    let usage = queue.loop_usage(job_id)?;
    let trace = serde_json::json!({
        "schema": "corvid.jobs.trace.v1",
        "job": {
            "id": job.id,
            "task": job.task,
            "status": job.status.as_str(),
            "attempts": job.attempts,
            "max_retries": job.max_retries,
            "budget_usd": job.budget_usd,
            "effect_summary": job.effect_summary,
            "replay_key": job.replay_key,
            "idempotency_key": job.idempotency_key,
            "output_kind": job.output_kind,
            "output_fingerprint": job.output_fingerprint,
            "failure_kind": job.failure_kind,
            "failure_fingerprint": job.failure_fingerprint,
            "approval_id": job.approval_id,
            "approval_expires_ms": job.approval_expires_ms,
            "created_ms": job.created_ms,
            "updated_ms": job.updated_ms
        },
        "checkpoints": checkpoints.into_iter().map(|checkpoint| serde_json::json!({
            "id": checkpoint.id,
            "sequence": checkpoint.sequence,
            "kind": checkpoint.kind.as_str(),
            "label": checkpoint.label,
            "payload_fingerprint": checkpoint.payload_fingerprint,
            "created_ms": checkpoint.created_ms
        })).collect::<Vec<_>>(),
        "audit": audit.into_iter().map(|event| serde_json::json!({
            "id": event.id,
            "event_kind": event.event_kind,
            "actor": event.actor,
            "approval_id": event.approval_id,
            "status_before": event.status_before,
            "status_after": event.status_after,
            "reason": event.reason,
            "created_ms": event.created_ms
        })).collect::<Vec<_>>(),
        "loop_usage": usage.map(|usage| serde_json::json!({
            "steps": usage.steps,
            "wall_ms": usage.wall_ms,
            "spend_usd": usage.spend_usd,
            "tool_calls": usage.tool_calls,
            "updated_ms": usage.updated_ms
        }))
    });
    let rendered = serde_json::to_string_pretty(&trace)?;
    println!("corvid jobs export-trace");
    println!("state: {}", state.display());
    println!("job: {job_id}");
    if let Some(out) = out {
        std::fs::write(out, rendered)
            .with_context(|| format!("failed to write job trace `{}`", out.display()))?;
        println!("out: {}", out.display());
    } else {
        println!("{rendered}");
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_wait_approval(
    state: &Path,
    worker_id: &str,
    lease_ttl_ms: u64,
    approval_id: &str,
    approval_expires_ms: u64,
    approval_reason: &str,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    println!("corvid jobs wait-approval");
    println!("state: {}", state.display());
    let Some(job) = queue.lease_next(worker_id, lease_ttl_ms)? else {
        println!("job: none");
        return Ok(0);
    };
    let waiting = queue.enter_approval_wait(
        &job.id,
        worker_id,
        approval_id,
        approval_expires_ms,
        approval_reason,
    )?;
    print_job_summary(&waiting);
    Ok(0)
}

pub(crate) fn cmd_jobs_approvals(state: &Path) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let jobs = queue.approval_waiting()?;
    println!("corvid jobs approvals");
    println!("state: {}", state.display());
    println!("approval_wait_count: {}", jobs.len());
    for job in jobs {
        print_job_summary(&job);
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_approval_decide(
    state: &Path,
    job_id: &str,
    approval_id: &str,
    decision: ApprovalDecisionArg,
    actor: &str,
    reason: Option<String>,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let job = queue.decide_approval_wait(job_id, approval_id, decision.into(), actor, reason)?;
    println!("corvid jobs approval decide");
    println!("state: {}", state.display());
    println!("decision: {}", decision.as_str());
    print_job_summary(&job);
    Ok(0)
}

pub(crate) fn cmd_jobs_approval_audit(state: &Path, job_id: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let events = queue.job_audit_events(job_id)?;
    println!("corvid jobs approval audit");
    println!("state: {}", state.display());
    println!("job: {job_id}");
    println!("audit_event_count: {}", events.len());
    for event in events {
        println!("audit: {}", event.id);
        println!("event_kind: {}", event.event_kind);
        println!("actor: {}", event.actor);
        println!(
            "approval_id: {}",
            event.approval_id.as_deref().unwrap_or("")
        );
        println!("status_before: {}", event.status_before);
        println!("status_after: {}", event.status_after);
        println!("reason: {}", event.reason.as_deref().unwrap_or(""));
        println!("created_ms: {}", event.created_ms);
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_loop_limits(
    state: &Path,
    job_id: &str,
    max_steps: Option<u64>,
    max_wall_ms: Option<u64>,
    max_spend_usd: Option<f64>,
    max_tool_calls: Option<u64>,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let limits = queue.set_loop_limits(
        job_id,
        max_steps,
        max_wall_ms,
        max_spend_usd,
        max_tool_calls,
    )?;
    println!("corvid jobs loop limits");
    println!("state: {}", state.display());
    print_loop_limits(&limits);
    Ok(0)
}

pub(crate) fn cmd_jobs_loop_record(
    state: &Path,
    job_id: &str,
    steps: u64,
    wall_ms: u64,
    spend_usd: f64,
    tool_calls: u64,
    actor: &str,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let report = queue.record_loop_usage(job_id, steps, wall_ms, spend_usd, tool_calls, actor)?;
    println!("corvid jobs loop record");
    println!("state: {}", state.display());
    print_loop_usage(&report.usage);
    println!("violated_bound_count: {}", report.violated_bounds.len());
    for bound in report.violated_bounds {
        println!("violated_bound: {bound}");
    }
    if let Some(job) = queue.get(job_id)? {
        println!("status: {}", job.status.as_str());
        println!(
            "failure_kind: {}",
            job.failure_kind.as_deref().unwrap_or("")
        );
        println!(
            "failure_fingerprint: {}",
            job.failure_fingerprint.as_deref().unwrap_or("")
        );
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_loop_usage(state: &Path, job_id: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    println!("corvid jobs loop usage");
    println!("state: {}", state.display());
    if let Some(limits) = queue.loop_limits(job_id)? {
        print_loop_limits(&limits);
    } else {
        println!("limits: none");
    }
    if let Some(usage) = queue.loop_usage(job_id)? {
        print_loop_usage(&usage);
    } else {
        println!("usage: none");
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_loop_heartbeat(
    state: &Path,
    job_id: &str,
    actor: &str,
    message: Option<String>,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let heartbeat = queue.record_loop_heartbeat(job_id, actor, message)?;
    println!("corvid jobs loop heartbeat");
    println!("state: {}", state.display());
    println!("job: {}", heartbeat.job_id);
    println!("actor: {}", heartbeat.actor);
    println!("message: {}", heartbeat.message.as_deref().unwrap_or(""));
    println!("last_heartbeat_ms: {}", heartbeat.last_heartbeat_ms);
    println!("updated_ms: {}", heartbeat.updated_ms);
    Ok(0)
}

pub(crate) fn cmd_jobs_loop_stall_policy(
    state: &Path,
    job_id: &str,
    stall_after_ms: u64,
    action: StallActionArg,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let policy = queue.set_stall_policy(job_id, stall_after_ms, action.into())?;
    println!("corvid jobs loop stall-policy");
    println!("state: {}", state.display());
    print_stall_policy(&policy);
    Ok(0)
}

pub(crate) fn cmd_jobs_loop_check_stall(state: &Path, job_id: &str, actor: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let check = queue.check_stall(job_id, actor)?;
    println!("corvid jobs loop check-stall");
    println!("state: {}", state.display());
    print_stall_check(&check);
    if let Some(job) = queue.get(job_id)? {
        println!("status: {}", job.status.as_str());
        println!(
            "failure_kind: {}",
            job.failure_kind.as_deref().unwrap_or("")
        );
        println!(
            "failure_fingerprint: {}",
            job.failure_fingerprint.as_deref().unwrap_or("")
        );
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_dlq(state: &Path) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let jobs = queue.dead_lettered()?;
    println!("corvid jobs dlq");
    println!("state: {}", state.display());
    println!("dead_lettered_count: {}", jobs.len());
    // A record written before its worker replaced secrets can still quote
    // one: every secret this environment names is replaced on the way out.
    let redaction = corvid_runtime::RedactionSet::from_env();
    for job in jobs {
        println!(
            "dead_lettered: {} task:{} attempts:{} failure_kind:{} failure_fingerprint:{} replay_key:{}",
            job.id,
            job.task,
            job.attempts,
            job.failure_kind.as_deref().unwrap_or(""),
            redaction.redact_within(job.failure_fingerprint.as_deref().unwrap_or("")),
            job.replay_key.as_deref().unwrap_or("")
        );
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_schedule_add(
    state: &Path,
    id: &str,
    cron: &str,
    zone: &str,
    task: &str,
    payload: &str,
    max_retries: u64,
    budget_usd: f64,
    effect_summary: Option<String>,
    replay_key_prefix: Option<String>,
    missed_policy: SchedulePolicyArg,
) -> Result<u8> {
    if let Some(parent) = state
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create jobs state dir `{}`", parent.display()))?;
    }
    let queue = DurableQueueRuntime::open(state)?;
    let payload = payload_json(payload, "schedule payload")?;
    let now = corvid_runtime::tracing::now_ms();
    let schedule = queue.upsert_schedule(QueueScheduleManifest {
        id: id.to_string(),
        cron: cron.to_string(),
        zone: zone.to_string(),
        task: task.to_string(),
        payload,
        max_retries,
        budget_usd,
        effect_summary,
        replay_key_prefix,
        missed_policy: missed_policy.into(),
        max_missed: None,
        last_checked_ms: now,
        last_fire_ms: None,
        created_ms: now,
        updated_ms: now,
    })?;
    println!("corvid jobs schedule add");
    println!("state: {}", state.display());
    print_schedule_summary(&schedule);
    Ok(0)
}

pub(crate) fn cmd_jobs_schedule_list(state: &Path) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let schedules = queue.list_schedules()?;
    println!("corvid jobs schedule list");
    println!("state: {}", state.display());
    println!("schedule_count: {}", schedules.len());
    for schedule in schedules {
        print_schedule_summary(&schedule);
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_schedule_recover(state: &Path, max_missed_per_schedule: usize) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let report = queue.recover_schedules(max_missed_per_schedule)?;
    println!("corvid jobs schedule recover");
    println!("state: {}", state.display());
    println!("scanned: {}", report.scanned);
    println!("enqueued: {}", report.enqueued);
    println!("skipped: {}", report.skipped);
    for recovery in report.recoveries {
        println!(
            "recovery: schedule:{} task:{} fire_ms:{} action:{} job:{} policy:{}",
            recovery.schedule_id,
            recovery.task,
            recovery.fire_ms,
            recovery.action,
            recovery.job_id.as_deref().unwrap_or(""),
            recovery.policy.as_str()
        );
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_limit_set(
    state: &Path,
    scope: LimitScopeArg,
    task: Option<&str>,
    max_leased: u64,
) -> Result<u8> {
    if let Some(parent) = state
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create jobs state dir `{}`", parent.display()))?;
    }
    let queue = DurableQueueRuntime::open(state)?;
    let limit = match scope {
        LimitScopeArg::Global => queue.set_global_concurrency_limit(max_leased)?,
        LimitScopeArg::Task => {
            let task = task.context("--task is required when --scope task")?;
            queue.set_task_concurrency_limit(task, max_leased)?
        }
    };
    println!("corvid jobs limit set");
    println!("state: {}", state.display());
    println!("scope: {}", limit.scope);
    println!("max_leased: {}", limit.limit);
    println!("updated_ms: {}", limit.updated_ms);
    Ok(0)
}

pub(crate) fn cmd_jobs_limit_list(state: &Path) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let limits = queue.list_concurrency_limits()?;
    println!("corvid jobs limit list");
    println!("state: {}", state.display());
    println!("limit_count: {}", limits.len());
    for limit in limits {
        println!(
            "limit: scope:{} max_leased:{} updated_ms:{}",
            limit.scope, limit.limit, limit.updated_ms
        );
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_checkpoint_add(
    state: &Path,
    job_id: &str,
    kind: CheckpointKindArg,
    label: &str,
    payload: &str,
    payload_fingerprint: Option<String>,
    step_sequence: Option<u64>,
) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let payload = serde_json::from_str(payload).context("checkpoint payload must be valid JSON")?;
    let checkpoint = match step_sequence {
        Some(sequence) => queue.record_step_checkpoint(
            job_id,
            kind.into(),
            label,
            payload,
            payload_fingerprint,
            sequence,
        )?,
        None => {
            queue.record_checkpoint(job_id, kind.into(), label, payload, payload_fingerprint)?
        }
    };
    println!("corvid jobs checkpoint add");
    println!("state: {}", state.display());
    print_checkpoint_summary(&checkpoint);
    Ok(0)
}

pub(crate) fn cmd_jobs_checkpoint_list(state: &Path, job_id: &str) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let checkpoints = queue.list_checkpoints(job_id)?;
    println!("corvid jobs checkpoint list");
    println!("state: {}", state.display());
    println!("job: {job_id}");
    println!("checkpoint_count: {}", checkpoints.len());
    for checkpoint in checkpoints {
        print_checkpoint_summary(&checkpoint);
    }
    Ok(0)
}

pub(crate) fn cmd_jobs_checkpoint_resume(state: &Path, job_id: &str, json: bool) -> Result<u8> {
    let queue = DurableQueueRuntime::open(state)?;
    let resume = queue.resume_state(job_id)?;
    if json {
        let checkpoints: Vec<_> = resume
            .checkpoints
            .iter()
            .map(|step| {
                serde_json::json!({
                    "sequence": step.sequence, "kind": step.kind.as_str(), "label": step.label,
                    "payload": step.payload, "payload_fingerprint": step.payload_fingerprint,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "job": resume.job.id, "status": resume.job.status.as_str(),
                "next_sequence": resume.next_sequence, "remaining_steps": resume.remaining_steps(),
                "remaining_tool_calls": resume.remaining_tool_calls(), "checkpoints": checkpoints,
            })
        );
        return Ok(0);
    }
    println!("corvid jobs checkpoint resume");
    println!("state: {}", state.display());
    println!("job: {}", resume.job.id);
    println!("status: {}", resume.job.status.as_str());
    println!("checkpoint_count: {}", resume.checkpoints.len());
    println!("next_sequence: {}", resume.next_sequence);
    if let Some(remaining) = resume.remaining_steps() {
        println!("remaining_steps: {remaining}");
    }
    if let Some(remaining) = resume.remaining_tool_calls() {
        println!("remaining_tool_calls: {remaining}");
    }
    if let Some(checkpoint) = resume.last_checkpoint {
        println!("last_checkpoint: {}", checkpoint.id);
        println!("last_kind: {}", checkpoint.kind.as_str());
        println!("last_label: {}", checkpoint.label);
        println!("last_sequence: {}", checkpoint.sequence);
    } else {
        println!("last_checkpoint: ");
    }
    Ok(0)
}

/// The tier the project at `source_path` runs its jobs on (`[jobs] run`).
/// A `corvid.toml` that cannot be read, or a value that names no tier,
/// refuses to start rather than guess.
fn native_jobs_tier(source_path: &std::path::Path) -> Result<corvid_types::JobTier> {
    match corvid_driver::project_config_for(source_path)? {
        Some((_, config)) => config.jobs.tier().map_err(anyhow::Error::msg),
        None => Ok(corvid_types::JobTier::Interpreter),
    }
}

/// Build the program's job runner for `[jobs] run = "native"`, or refuse
/// to start with why native code cannot run it.
/// A worker started with `--for-tests` builds its runner for tests too, so
/// the runner reads the test switches the worker already said are on; any
/// other worker builds a plain runner, which never reads one.
fn build_job_runner(source_path: &std::path::Path, for_tests: bool) -> Result<std::path::PathBuf> {
    let options = corvid_driver::NativeBuildOptions { for_tests, ..Default::default() };
    let built = corvid_driver::build_job_runner_to_disk_with(source_path, &[], &options)
        .with_context(|| format!("`[jobs] run = \"native\"`: failed to build the job runner for `{}`", source_path.display()))?;
    match built.output_path {
        Some(runner) => Ok(runner),
        None => anyhow::bail!(
            "`[jobs] run = \"native\"`, and `{}` cannot run as compiled code:\n{}Run its jobs on the interpreter with `[jobs] run = \"interpreter\"`.",
            source_path.display(),
            corvid_driver::render_all_pretty(&built.diagnostics, source_path, &built.source)
        ),
    }
}
