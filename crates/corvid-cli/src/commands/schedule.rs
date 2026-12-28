//! `corvid schedule run` — the governed-cron runner.
//!
//! Language-level `schedule "<cron>" zone "<zone>" -> agent(args)`
//! declarations become durable-queue schedule manifests, and a
//! scheduler tick loop + the existing worker pool fire them: due
//! fires enqueue idempotently (the queue's dedup + missed-fire
//! policies apply), leased jobs execute the target agent through the
//! interpreter, and `@replayable` agents record per-job traces —
//! scheduled work inherits tracing, retries, dead-letters, and
//! replay from the durable-jobs machinery instead of reinventing
//! any of it.

use anyhow::{Context, Result};
use corvid_ast::{Decl, Expr, Literal, MissedRuns, ScheduleDecl};
use corvid_runtime::queue::{DurableQueueRuntime, QueueScheduleManifest, ScheduleMissedPolicy};
use std::path::Path;

pub(crate) fn cmd_schedule_run(
    source: &Path,
    state: &Path,
    workers: usize,
    lease_ttl_ms: u64,
    poll_ms: u64,
    max_runtime_ms: u64,
    max_missed_per_schedule: usize,
    tools_cdylib: Option<&Path>,
    for_tests: bool,
) -> Result<u8> {
    use corvid_driver::compile_program_at_path;
    use corvid_runtime::worker_pool::WorkerPool;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    let source_text = std::fs::read_to_string(source)
        .with_context(|| format!("failed to read schedule source `{}`", source.display()))?;

    // Schedules live in the AST only (they are audit/runtime
    // manifests, not executable IR). A file with none is told so before
    // anything is compiled.
    let tokens = corvid_syntax::lex(&source_text).map_err(|errors| {
        anyhow::anyhow!("cannot lex `{}`: {errors:?}", source.display())
    })?;
    let (file, parse_errors) = corvid_syntax::parse_file(&tokens);
    if !parse_errors.is_empty() {
        anyhow::bail!("cannot parse `{}`: {parse_errors:?}", source.display());
    }
    if !file.decls.iter().any(|decl| matches!(decl, Decl::Schedule(_))) {
        anyhow::bail!(
            "`{}` declares no `schedule` blocks — nothing to run.\n\
             Declare one like:\n\
             \n    \
             schedule \"0 8 * * *\" zone \"UTC\" -> daily_brief(\"morning\"):\n        \
                 missed: run once\n        \
                 retries: 3",
            source.display()
        );
    }

    // The executor resolves agent bodies from the compiled IR — the
    // same pipeline `corvid jobs run` uses. The checked program says which
    // agent each schedule runs.
    let program = compile_program_at_path(&source_text, source, None).map_err(|diags| {
        let rendered = diags
            .into_iter()
            .map(|d| format!("- {d}"))
            .collect::<Vec<_>>()
            .join("\n");
        anyhow::anyhow!(
            "failed to compile schedule source `{}`:\n{}",
            source.display(),
            rendered
        )
    })?;
    // Each schedule with the agent a job of it names: the one the compiler
    // bound its target to, by its job name, so an agent a `use ... as` name
    // brings in is run by its module and its own name, never taken for an
    // agent of the same name in another file.
    let mut manifests = Vec::new();
    for (index, schedule) in program
        .file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Schedule(schedule) => Some(schedule),
            _ => None,
        })
        .enumerate()
    {
        let Some(agent) = corvid_types::scheduled_agent(schedule, &program.resolved, &program.checked) else {
            anyhow::bail!(
                "schedule \"{}\" -> {}(...): `{}` is not an agent this program can run",
                schedule.cron,
                schedule.target.name,
                schedule.target.name,
            );
        };
        let task = match agent {
            corvid_types::ScheduledAgent::Local(id) => program.ir.job_name_in(None, &program.resolved.symbols.get(id).name),
            corvid_types::ScheduledAgent::Imported(target) => program.ir.job_name_in(Some(Path::new(&target.module_path)), &target.name),
        };
        manifests.push((manifest_for(schedule, index, task)?, schedule.args.len()));
    }
    let ir = program.ir;

    let queue = Arc::new(DurableQueueRuntime::open(state)?);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let job_executor = runtime.block_on(super::jobs::job_worker(ir, &source_text, source, queue.clone(), tools_cdylib, "corvid schedule run", for_tests))?;

    println!("corvid schedule run");
    println!("state: {}", state.display());
    println!("source: {}", source.display());
    println!("workers: {workers}  poll_ms: {poll_ms}  lease_ttl_ms: {lease_ttl_ms}");
    if max_runtime_ms > 0 {
        println!("max_runtime_ms: {max_runtime_ms}");
    } else {
        println!("max_runtime_ms: 0 (run until Ctrl-C)");
    }

    // Register every declaration as a durable schedule manifest.
    // Upsert keyed on a stable id, so re-running the command after an
    // edit updates the cron/args in place and the fire cursor
    // (`last_checked_ms` / dedup table) carries over.
    for (manifest, args) in manifests {
        let stored = queue.upsert_schedule(manifest)?;
        println!(
            "schedule registered: {} — \"{}\" zone \"{}\" -> {}({} arg{})",
            stored.id,
            stored.cron,
            stored.zone,
            stored.task,
            args,
            if args == 1 { "" } else { "s" },
        );
    }

    let pool = WorkerPool::new(queue.clone(), workers)
        .with_executor(job_executor)
        .with_dead_letter_report(super::jobs::dead_letter_lines())
        .with_lease_lost_report(super::jobs::lease_lost_lines())
        .with_lease_ttl_ms(lease_ttl_ms)
        .with_idle_poll_ms(poll_ms.min(200).max(50));
    let drain = pool.drain_handle();
    let counters = pool.counters();
    let drain_for_signal = drain.clone();
    let drain_for_ticker = drain.clone();

    // Scheduler tick loop on its own OS thread (the queue is a
    // blocking SQLite surface). Each tick enqueues the fires that came
    // due since the tick before, and its first tick applies each
    // schedule's `missed:` policy to what came due while no scheduler
    // ran. Idempotent per (schedule, fire-time).
    let ticker_queue = queue.clone();
    let ticker = std::thread::spawn(move || {
        // When the previous tick looked. A fire that comes due after it
        // came due while this scheduler was running, so it is on time and
        // runs; the first tick has none, and what it finds was missed.
        let mut running_since: Option<u64> = None;
        while !drain_for_ticker.load(Ordering::SeqCst) {
            let looked = corvid_runtime::now_ms();
            match ticker_queue.tick_schedules(running_since, max_missed_per_schedule) {
                Ok(report) => {
                    if report.enqueued > 0 {
                        println!(
                            "tick: enqueued {} due fire(s) across {} schedule(s)",
                            report.enqueued, report.scanned
                        );
                    }
                    // A fire the scheduler decides not to run is said, with
                    // why: silence here hid a schedule that never ran.
                    if report.skipped > 0 {
                        println!(
                            "tick: skipped {} fire(s) that came due while the scheduler was not running (their schedules' `missed:` policy)",
                            report.skipped
                        );
                    }
                }
                Err(err) => eprintln!("scheduler tick failed: {err}"),
            }
            running_since = Some(looked);
            std::thread::sleep(std::time::Duration::from_millis(poll_ms));
        }
    });

    runtime.block_on(async move {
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
    let _ = ticker.join();

    println!("{}", super::jobs::result_line(&counters));
    Ok(0)
}

/// Build the durable-queue manifest for one language `schedule`
/// declaration, whose jobs run the agent `task`. The manifest id is stable
/// across runs (target name as written + declaration position) so upsert
/// updates in place.
fn manifest_for(schedule: &ScheduleDecl, index: usize, task: String) -> Result<QueueScheduleManifest> {
    let payload = serde_json::Value::Array(
        schedule
            .args
            .iter()
            .enumerate()
            .map(|(pos, arg)| literal_arg_to_json(schedule, pos, arg))
            .collect::<Result<Vec<_>>>()?,
    );
    let id = format!("sched_{}_{index}", schedule.target.name);
    let effect_summary = if schedule.effect_row.effects.is_empty() {
        None
    } else {
        Some(
            schedule
                .effect_row
                .effects
                .iter()
                .map(|effect| effect.name.name.clone())
                .collect::<Vec<_>>()
                .join(","),
        )
    };
    // The policy the source declares (schedule policy SP-1); the checker
    // refuses a schedule without one (`E0283`).
    let (Some(missed), Some(retries)) = (schedule.missed, schedule.retries) else {
        anyhow::bail!(
            "schedule \"{}\" -> {}(...) does not say what happens to a missed run or a failed one (E0283); declare `missed:` and `retries:`, or run `corvid upgrade apply` to write today's behavior",
            schedule.cron,
            schedule.target.name,
        );
    };
    let (missed_policy, max_missed) = match missed {
        MissedRuns::Skip => (ScheduleMissedPolicy::SkipMissed, None),
        MissedRuns::RunOnce => (ScheduleMissedPolicy::FireOnceOnRecovery, None),
        MissedRuns::RunEach { up_to } => (ScheduleMissedPolicy::EnqueueAllBounded, Some(u64::from(up_to))),
    };
    Ok(QueueScheduleManifest {
        id: id.clone(),
        cron: schedule.cron.clone(),
        zone: schedule.zone.clone(),
        task,
        payload,
        max_retries: u64::from(retries),
        budget_usd: 0.0,
        effect_summary,
        replay_key_prefix: Some(id),
        missed_policy,
        max_missed,
        last_checked_ms: 0,
        last_fire_ms: None,
        created_ms: 0,
        updated_ms: 0,
    })
}

/// Schedule args must be literals: the manifest is a static, durable
/// artifact evaluated long after (and independently of) any program
/// run, so there is no frame to evaluate an arbitrary expression in.
/// Computation belongs inside the target agent.
fn literal_arg_to_json(
    schedule: &ScheduleDecl,
    position: usize,
    arg: &Expr,
) -> Result<serde_json::Value> {
    let Expr::Literal { value, .. } = arg else {
        anyhow::bail!(
            "schedule \"{}\" -> {}(...): argument {} is not a literal.\n\
             Schedule arguments become a durable manifest evaluated at fire time, \
             so they must be Int/Float/String/Bool literals — move computation \
             into the target agent's body.",
            schedule.cron,
            schedule.target.name,
            position + 1,
        );
    };
    Ok(match value {
        Literal::Int(n) => serde_json::json!(n),
        Literal::Float { value: f, .. } => serde_json::json!(f),
        Literal::String(s) => serde_json::json!(s),
        Literal::Bool(b) => serde_json::json!(b),
        Literal::Nothing => serde_json::Value::Null,
        // A duration's JSON form is its ISO 8601 text, as `to_json` writes it.
        Literal::Duration { count, unit } => serde_json::json!(corvid_types::duration_literal_value(count, unit)
            .map_err(|message| anyhow::anyhow!("schedule \"{}\": {message}", schedule.cron))?
            .to_string()),
    })
}
