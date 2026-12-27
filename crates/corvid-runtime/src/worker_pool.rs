//! Multi-worker durable-queue runner — slice 38K.
//!
//! Phase 38 originally shipped only `DurableQueueRuntime::run_one_*`,
//! a single-shot path that leases one job, runs an executor
//! closure, completes/fails it, and returns. The audit flagged
//! that as "no multi-worker job runner" — there was no way to
//! scale concurrency past one without an external scheduler.
//!
//! 38K introduces `WorkerPool`: a configurable async worker pool
//! that runs N tokio tasks, each contesting the durable queue's
//! lease lock. The pool guarantees lease exclusivity (the queue's
//! existing `lease_next_at` UPDATE handles that under the hood),
//! supports graceful drain (signal → workers stop pulling new
//! work, in-flight jobs complete, then exit), and surfaces a
//! shared completion counter the test corpus consults to prove
//! "exactly one of N workers ran each job."
//!
//! The pool does NOT know how to *execute* arbitrary task logic —
//! that is application-specific. The caller supplies a
//! `JobExecutor` closure that turns a `QueueJob` into a
//! `JobOutcome` (success / failure / retry-with-delay). The
//! shipped CLI wraps a no-op executor for smoke tests; production
//! callers wire their own executor via `WorkerPool::with_executor`.

use crate::errors::RuntimeError;
use crate::held_lease::{HeldLease, LeaseSignal};
use crate::queue::{DurableQueueRuntime, QueueJob};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::sleep;

/// Public Corvid guarantee id this module enforces:
/// `jobs.lease_exclusivity`.
///
/// A job lease prevents two workers from running the same job
/// concurrently. The pool runs N tokio tasks each contesting
/// `lease_next_at` on the durable queue; the SQLite UPDATE that
/// flips `pending` -> `leased` is atomic, so exactly one worker
/// wins each contention round. Tagged at module level (and queryable
/// through `WorkerPool::guarantee_id`) so the inverse-coverage
/// sentinel in `corvid-guarantees` can confirm this enforcement
/// site is wired to the registry row.
pub const GUARANTEE_ID_LEASE_EXCLUSIVITY: &str = "jobs.lease_exclusivity";

/// Outcome the executor reports for a single leased job. The
/// pool calls `complete_leased` (Success), `fail_leased` (Failure),
/// `wait_leased` (Wait) or `dead_letter_leased` (Skip).
///
/// `Skip` means the job's task names no agent and no action of the
/// program: a job added by hand, or one stored before the program renamed
/// or removed the agent. No attempt can run it, so the pool fails it at
/// once, dead-lettered with the reason
/// [`crate::job_arguments::task_not_declared`] gives, and it is never
/// leased again until someone requeues it. A queue belongs to one program;
/// such a job is never left for another worker to find.
///
/// Its JSON form, tagged by `"outcome"` (`success`, `failure`, `wait`,
/// `skip`), is the record a compiled program run as a durable job writes
/// for its worker (native durable jobs ND-1), so the worker reads back the
/// very outcome the interpreter's executor would have returned.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum JobOutcome {
    Success {
        output_kind: Option<String>,
        output_fingerprint: Option<String>,
    },
    Failure {
        failure_kind: String,
        failure_fingerprint: String,
        base_delay_ms: u64,
    },
    /// Waiting for something outside the program (batch requests BR-2):
    /// released to run again at `until_ms`, using no attempt.
    Wait {
        until_ms: u64,
        reason: String,
    },
    Skip,
}

impl JobOutcome {
    pub fn success() -> Self {
        Self::Success {
            output_kind: None,
            output_fingerprint: None,
        }
    }
}

/// Synchronous executor signature. The pool runs the executor on
/// `tokio::task::spawn_blocking` so a synchronous LLM/HTTP call
/// inside it does not block the tokio reactor. Production
/// executors that are async themselves can do the work on a
/// dedicated runtime; the pool's contract is sync-call.
///
/// The pool keeps the job's lease while the executor runs
/// (`crate::held_lease`), and hands it the lease's signal: an executor
/// that can stop its work when the lease is lost does, and whatever it
/// returns then is not recorded.
pub type JobExecutor =
    Arc<dyn Fn(&QueueJob, &LeaseSignal) -> Result<JobOutcome, RuntimeError> + Send + Sync>;

/// Told of each job the pool dead-letters, as it happens, with the job as
/// recorded: its id, task, `failure_kind` and `failure_fingerprint`. The
/// CLI prints a line for each, so a job that will not run again is said
/// while the worker runs, not found later in `corvid jobs dlq`.
pub type DeadLetterReport = Arc<dyn Fn(&QueueJob) + Send + Sync>;

/// Told of each job a worker of the pool stopped working on because it no
/// longer held the job's lease, with the job's id and why. Nothing was
/// recorded for the job: it is for whoever holds it now to finish.
pub type LeaseLostReport = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// Multi-worker pool over a `DurableQueueRuntime`. Each worker is
/// a tokio task that loops:
///
///   1. Try `lease_next_at(worker_id, lease_ttl_ms, now_ms())`.
///   2. If a job came back, run the executor, keeping the lease renewed
///      while it runs; finalise via `complete_leased` / `fail_leased` /
///      release, unless the lease was lost.
///   3. If no job or pool is paused, sleep `idle_poll_ms` and
///      retry until the drain flag flips.
pub struct WorkerPool {
    queue: Arc<DurableQueueRuntime>,
    executor: JobExecutor,
    workers: usize,
    lease_ttl_ms: u64,
    idle_poll_ms: u64,
    drain: Arc<AtomicBool>,
    counter_succeeded: Arc<AtomicU64>,
    counter_failed: Arc<AtomicU64>,
    counter_waiting: Arc<AtomicU64>,
    counter_lost: Arc<AtomicU64>,
    dead_letter_report: Option<DeadLetterReport>,
    lease_lost_report: Option<LeaseLostReport>,
}

impl WorkerPool {
    /// Stable id of the public Corvid guarantee this type enforces.
    /// Mirrors the `ReplayDivergence::guarantee_id` pattern so any
    /// caller (logs, audits, observability dashboards) can
    /// programmatically link the pool's lease-exclusivity behavior
    /// back to the canonical registry row.
    pub const fn guarantee_id() -> &'static str {
        GUARANTEE_ID_LEASE_EXCLUSIVITY
    }

    /// Construct a pool with `workers` async tasks contesting the
    /// queue. Default lease TTL = 60s; default idle poll = 100ms.
    pub fn new(queue: Arc<DurableQueueRuntime>, workers: usize) -> Self {
        // The default executor is a no-op that succeeds every job
        // — useful for smoke testing the pool semantics without
        // wiring a real LLM/tool layer. Production callers
        // override via `with_executor`.
        let default_executor: JobExecutor =
            Arc::new(|_job, _lease| Ok(JobOutcome::success()));
        Self {
            queue,
            executor: default_executor,
            workers: workers.max(1),
            lease_ttl_ms: 60_000,
            idle_poll_ms: 100,
            drain: Arc::new(AtomicBool::new(false)),
            counter_succeeded: Arc::new(AtomicU64::new(0)),
            counter_failed: Arc::new(AtomicU64::new(0)),
            counter_waiting: Arc::new(AtomicU64::new(0)),
            counter_lost: Arc::new(AtomicU64::new(0)),
            dead_letter_report: None,
            lease_lost_report: None,
        }
    }

    pub fn with_executor(mut self, executor: JobExecutor) -> Self {
        self.executor = executor;
        self
    }

    /// Tell `report` of each job this pool dead-letters, when it does.
    pub fn with_dead_letter_report(mut self, report: DeadLetterReport) -> Self {
        self.dead_letter_report = Some(report);
        self
    }

    /// Tell `report` of each job a worker of this pool stopped working on
    /// because it lost the job's lease, when it does.
    pub fn with_lease_lost_report(mut self, report: LeaseLostReport) -> Self {
        self.lease_lost_report = Some(report);
        self
    }

    pub fn with_lease_ttl_ms(mut self, lease_ttl_ms: u64) -> Self {
        self.lease_ttl_ms = lease_ttl_ms;
        self
    }

    pub fn with_idle_poll_ms(mut self, idle_poll_ms: u64) -> Self {
        self.idle_poll_ms = idle_poll_ms;
        self
    }

    /// Pre-attached drain handle for tests + CLI. Tests can flip
    /// this to true to signal graceful shutdown without owning
    /// the pool itself.
    pub fn drain_handle(&self) -> Arc<AtomicBool> {
        self.drain.clone()
    }

    /// Counters the test corpus + the CLI consult to assert
    /// per-job outcomes after `join_all` returns. The values are
    /// stable post-drain.
    pub fn counters(&self) -> WorkerPoolCounters {
        WorkerPoolCounters {
            succeeded: self.counter_succeeded.clone(),
            failed: self.counter_failed.clone(),
            waiting: self.counter_waiting.clone(),
            lost: self.counter_lost.clone(),
        }
    }

    /// Spawn the worker tasks and return their handles. The
    /// caller `join_all`s them after flipping the drain flag.
    pub fn spawn(&self) -> Vec<JoinHandle<()>> {
        let mut handles = Vec::with_capacity(self.workers);
        // Every secret the worker's environment names, replaced in what a
        // failed run said before it is stored or reported: an agent's error
        // can quote a value it was given, and a job's record is read by
        // `corvid jobs dlq`, `inspect` and the line the CLI prints.
        let redaction = Arc::new(crate::redact::RedactionSet::from_env());
        // A lease names one holder. Two pools on one queue, such as two
        // `corvid jobs run` processes, would both have a `worker-0`, and
        // one could then complete or renew a job the other had taken. So
        // each pool's workers carry the pool's own random tag.
        let pool_tag: String = crate::sign_in::pkce::random_token().chars().take(10).collect();
        for worker_index in 0..self.workers {
            let worker_id = format!("worker-{worker_index}-{pool_tag}");
            let queue = self.queue.clone();
            let executor = self.executor.clone();
            let drain = self.drain.clone();
            let lease_ttl_ms = self.lease_ttl_ms;
            let idle_poll_ms = self.idle_poll_ms;
            let succeeded = self.counter_succeeded.clone();
            let failed = self.counter_failed.clone();
            let waiting = self.counter_waiting.clone();
            let lost = self.counter_lost.clone();
            let report = self.dead_letter_report.clone();
            let lost_report = self.lease_lost_report.clone();
            let redaction = redaction.clone();
            handles.push(tokio::spawn(async move {
                worker_loop(
                    worker_id,
                    queue,
                    executor,
                    drain,
                    lease_ttl_ms,
                    idle_poll_ms,
                    succeeded,
                    failed,
                    waiting,
                    lost,
                    report,
                    lost_report,
                    redaction,
                )
                .await;
            }));
        }
        handles
    }

    /// Convenience: spawn workers, wait for drain, return when
    /// every worker has stopped. Tests call this after seeding
    /// the queue + flipping drain on the handle.
    pub async fn run_until_drained(self) {
        let handles = self.spawn();
        for handle in handles {
            let _ = handle.await;
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkerPoolCounters {
    pub succeeded: Arc<AtomicU64>,
    pub failed: Arc<AtomicU64>,
    /// Runs released to wait for something outside the program, such as a
    /// provider's batch (`JobOutcome::Wait`).
    pub waiting: Arc<AtomicU64>,
    /// Runs a worker stopped because it no longer held the job's lease.
    /// Nothing was recorded for them, so they are in no other count.
    pub lost: Arc<AtomicU64>,
}

impl WorkerPoolCounters {
    pub fn succeeded(&self) -> u64 {
        self.succeeded.load(Ordering::SeqCst)
    }
    /// Failed attempts, those retried and those dead-lettered, a job whose
    /// task the program does not declare among them.
    pub fn failed(&self) -> u64 {
        self.failed.load(Ordering::SeqCst)
    }
    pub fn waiting(&self) -> u64 {
        self.waiting.load(Ordering::SeqCst)
    }
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::SeqCst)
    }
    /// Every run this pool recorded an outcome for.
    pub fn total(&self) -> u64 {
        self.succeeded() + self.failed() + self.waiting()
    }
}

#[allow(clippy::too_many_arguments)]
async fn worker_loop(
    worker_id: String,
    queue: Arc<DurableQueueRuntime>,
    executor: JobExecutor,
    drain: Arc<AtomicBool>,
    lease_ttl_ms: u64,
    idle_poll_ms: u64,
    succeeded: Arc<AtomicU64>,
    failed: Arc<AtomicU64>,
    waiting: Arc<AtomicU64>,
    lost: Arc<AtomicU64>,
    report: Option<DeadLetterReport>,
    lost_report: Option<LeaseLostReport>,
    redaction: Arc<crate::redact::RedactionSet>,
) {
    loop {
        if drain.load(Ordering::SeqCst) {
            return;
        }
        let lease = {
            let queue = queue.clone();
            let worker_id = worker_id.clone();
            tokio::task::spawn_blocking(move || queue.lease_next(&worker_id, lease_ttl_ms))
                .await
                .unwrap_or_else(|_| {
                    Err(RuntimeError::Other(
                        "lease_next worker task panicked".to_string(),
                    ))
                })
        };
        let job = match lease {
            Ok(Some(job)) => job,
            Ok(None) => {
                // No work; sleep and retry.
                if drain.load(Ordering::SeqCst) {
                    return;
                }
                sleep(Duration::from_millis(idle_poll_ms)).await;
                continue;
            }
            Err(_) => {
                // Transient error — back off and try again.
                sleep(Duration::from_millis(idle_poll_ms.max(50))).await;
                continue;
            }
        };

        // The lease is kept for as long as the job runs, however long that
        // is, and no longer: the heartbeat ends with this worker.
        let held = HeldLease::keep(queue.clone(), job.id.clone(), worker_id.clone(), lease_ttl_ms);
        let lease = held.signal();

        // Run the executor on a blocking thread so a synchronous
        // long-running tool/LLM call does not block the reactor.
        let exec = executor.clone();
        let job_for_exec = job.clone();
        let outcome = tokio::task::spawn_blocking(move || (exec)(&job_for_exec, &lease))
            .await
            .unwrap_or_else(|_| {
                Err(RuntimeError::Other(format!(
                    "executor panicked on job {}",
                    job.id
                )))
            });

        // A worker that lost the lease does not complete, fail or release
        // the job: it is for whoever holds it now. The queue kept why.
        if held.release() {
            lost.fetch_add(1, Ordering::SeqCst);
            tell_lease_lost(&queue, &job.id, &worker_id, &lost_report).await;
            continue;
        }

        let queue_for_finalise = queue.clone();
        let worker_id_for_finalise = worker_id.clone();
        let job_id = job.id.clone();
        let task = job.task.clone();
        let redaction = redaction.clone();
        let finalise = tokio::task::spawn_blocking(move || match outcome {
            Ok(JobOutcome::Success {
                output_kind,
                output_fingerprint,
            }) => {
                queue_for_finalise
                    .complete_leased(&job_id, &worker_id_for_finalise, output_kind, output_fingerprint)
                    .map(|_| WorkerOutcome::Succeeded)
            }
            Ok(JobOutcome::Failure {
                failure_kind,
                failure_fingerprint,
                base_delay_ms,
            }) => queue_for_finalise
                .fail_leased(
                    &job_id,
                    &worker_id_for_finalise,
                    failure_kind,
                    redaction.redact_within(&failure_fingerprint),
                    base_delay_ms,
                )
                .map(WorkerOutcome::Failed),
            Ok(JobOutcome::Wait { until_ms, reason }) => queue_for_finalise
                .wait_leased(&job_id, &worker_id_for_finalise, until_ms, redaction.redact_within(&reason))
                .map(|_| WorkerOutcome::Waiting),
            // The task names no agent of the program: no attempt can run
            // it, so it fails now, for good, saying why and what to do.
            Ok(JobOutcome::Skip) => queue_for_finalise
                .dead_letter_leased(
                    &job_id,
                    &worker_id_for_finalise,
                    crate::job_arguments::TASK_NOT_DECLARED,
                    redaction.redact_within(&crate::job_arguments::task_not_declared(&task, &job_id)),
                )
                .map(WorkerOutcome::Failed),
            Err(err) => Err(err),
        })
        .await
        .unwrap_or_else(|_| {
            Err(RuntimeError::Other(
                "finalise task panicked".to_string(),
            ))
        });
        match finalise {
            Ok(WorkerOutcome::Succeeded) => {
                succeeded.fetch_add(1, Ordering::SeqCst);
            }
            Ok(WorkerOutcome::Failed(recorded)) => {
                failed.fetch_add(1, Ordering::SeqCst);
                if recorded.status == crate::queue::QueueJobStatus::DeadLettered {
                    if let Some(report) = &report {
                        report(&recorded);
                    }
                }
            }
            Ok(WorkerOutcome::Waiting) => {
                waiting.fetch_add(1, Ordering::SeqCst);
            }
            Err(_) => {
                // The outcome was refused. When the lease went between the
                // check above and the write, the job is another worker's
                // and this run is lost, not failed.
                let held_still = {
                    let (queue, job_id, worker_id) = (queue.clone(), job.id.clone(), worker_id.clone());
                    tokio::task::spawn_blocking(move || queue.holds_lease(&job_id, &worker_id).unwrap_or(true)).await.unwrap_or(true)
                };
                if held_still {
                    // Lease will expire on its own; the next worker
                    // re-leases. Counted as failed for visibility.
                    failed.fetch_add(1, Ordering::SeqCst);
                } else {
                    lost.fetch_add(1, Ordering::SeqCst);
                    let (queue_for_record, job_id, holder) = (queue.clone(), job.id.clone(), worker_id.clone());
                    let _ = tokio::task::spawn_blocking(move || queue_for_record.record_lease_lost(&job_id, &holder)).await;
                    tell_lease_lost(&queue, &job.id, &worker_id, &lost_report).await;
                }
            }
        }
    }
}

/// Tell the pool's report that `worker_id` stopped work on `job_id`, with
/// the reason the queue kept (`DurableQueueRuntime::record_lease_lost`).
async fn tell_lease_lost(queue: &Arc<DurableQueueRuntime>, job_id: &str, worker_id: &str, report: &Option<LeaseLostReport>) {
    let Some(report) = report else { return };
    let why = {
        let (queue, job_id, worker_id) = (queue.clone(), job_id.to_string(), worker_id.to_string());
        tokio::task::spawn_blocking(move || queue.lease_lost_reason(&job_id, &worker_id)).await.ok().flatten()
    };
    report(job_id, why.as_deref().unwrap_or("its lease was lost"));
}

#[derive(Debug, Clone)]
enum WorkerOutcome {
    Succeeded,
    /// The job as recorded after the failed attempt.
    Failed(QueueJob),
    Waiting,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::DurableQueueRuntime;
    use serde_json::json;
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    fn open_queue(path: &std::path::Path) -> Arc<DurableQueueRuntime> {
        Arc::new(DurableQueueRuntime::open(path).unwrap())
    }

    /// Slice 38K positive: a 4-worker pool over a 16-job queue
    /// drains every job exactly once. The shared `seen_ids`
    /// dictionary captures each (worker, job_id) pair the
    /// executor touched; we assert no job id appears twice.
    #[tokio::test]
    async fn t38k_pool_runs_each_job_exactly_once() {
        let dir = tempfile::tempdir().unwrap();
        let queue = open_queue(&dir.path().join("queue.db"));
        // Seed 16 jobs.
        let mut expected_ids = BTreeSet::new();
        for i in 0..16 {
            let job = queue
                .enqueue_typed(
                    "noop",
                    json!({"i": i}),
                    None,
                    1,
                    0.0,
                    Some("test".to_string()),
                    Some(format!("rk:{i}")),
                )
                .unwrap();
            expected_ids.insert(job.id);
        }

        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_ref = seen.clone();
        let executor: JobExecutor = Arc::new(move |job, _| {
            seen_ref.lock().unwrap().push(job.id.clone());
            Ok(JobOutcome::success())
        });

        let pool = WorkerPool::new(queue.clone(), 4)
            .with_executor(executor)
            .with_lease_ttl_ms(5_000)
            .with_idle_poll_ms(10);
        let drain = pool.drain_handle();
        let counters = pool.counters();

        let handles = pool.spawn();
        // Wait until all 16 succeed, then drain.
        let timeout_ms = 5_000;
        let start = std::time::Instant::now();
        loop {
            if counters.succeeded() >= 16 {
                break;
            }
            if start.elapsed().as_millis() as u64 > timeout_ms {
                panic!(
                    "timed out waiting for 16 successes (succeeded={}, failed={}, waiting={})",
                    counters.succeeded(),
                    counters.failed(),
                    counters.waiting()
                );
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drain.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.await;
        }

        // Each enqueued job ran exactly once.
        let observed: Vec<String> = seen.lock().unwrap().clone();
        let observed_set: BTreeSet<&String> = observed.iter().collect();
        assert_eq!(
            observed.len(),
            observed_set.len(),
            "no job ran twice: {observed:?}"
        );
        assert_eq!(observed.len(), 16);
        let observed_ids: BTreeSet<String> = observed.into_iter().collect();
        assert_eq!(observed_ids, expected_ids);
        assert_eq!(counters.succeeded(), 16);
        assert_eq!(counters.failed(), 0);
    }

    /// Slice 38K positive: graceful drain — signal the drain
    /// flag mid-flight, in-flight jobs complete, no new work is
    /// claimed afterward. We seed the queue with more jobs than
    /// can run before the drain signal fires; the surplus must
    /// remain pending.
    #[tokio::test]
    async fn t38k_pool_drains_gracefully_without_claiming_new_work() {
        let dir = tempfile::tempdir().unwrap();
        let queue = open_queue(&dir.path().join("queue.db"));
        // Seed 8 jobs; only the first batch should be claimed
        // before drain fires.
        for i in 0..8 {
            queue
                .enqueue_typed(
                    "noop",
                    json!({"i": i}),
                    None,
                    1,
                    0.0,
                    Some("test".to_string()),
                    Some(format!("rk:{i}")),
                )
                .unwrap();
        }
        // Slow executor: each call sleeps so the drain signal can
        // fire mid-flight.
        let executor: JobExecutor = Arc::new(|_, _| {
            std::thread::sleep(Duration::from_millis(100));
            Ok(JobOutcome::success())
        });
        let pool = WorkerPool::new(queue.clone(), 2)
            .with_executor(executor)
            .with_lease_ttl_ms(5_000)
            .with_idle_poll_ms(20);
        let drain = pool.drain_handle();
        let counters = pool.counters();
        let handles = pool.spawn();

        // Let workers grab some jobs, then drain.
        tokio::time::sleep(Duration::from_millis(50)).await;
        drain.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.await;
        }

        // At least one job ran; not all 8 (drain fired before the
        // queue was empty).
        let succeeded = counters.succeeded();
        assert!(succeeded >= 1, "at least one job ran");
        assert!(
            succeeded < 8,
            "drain stopped further claims: succeeded={succeeded}"
        );

        // Pending jobs survive the drain (status is `pending` or
        // `retry_wait`, not `succeeded`).
        let post_drain_jobs = queue.list().unwrap();
        let pending_after: Vec<&str> = post_drain_jobs
            .iter()
            .filter(|j| {
                matches!(
                    j.status,
                    crate::queue::QueueJobStatus::Pending
                        | crate::queue::QueueJobStatus::RetryWait
                )
            })
            .map(|j| j.id.as_str())
            .collect();
        assert!(
            !pending_after.is_empty(),
            "drain leaves work for the next pool: {post_drain_jobs:?}"
        );
    }

    /// Slice 38K adversarial (T1 lease exclusivity, runtime
    /// edition): two workers contesting the same queue cannot
    /// both lease the same job. We enqueue a single job, run two
    /// workers for a short window, and assert only ONE worker
    /// ever held the job lease.
    #[tokio::test]
    async fn t38k_two_workers_cannot_both_lease_same_job() {
        let dir = tempfile::tempdir().unwrap();
        let queue = open_queue(&dir.path().join("queue.db"));
        queue
            .enqueue_typed(
                "noop",
                json!({"once": true}),
                None,
                1,
                0.0,
                Some("test".to_string()),
                Some("rk:once".to_string()),
            )
            .unwrap();

        let observed: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let observed_ref = observed.clone();
        let executor: JobExecutor = Arc::new(move |job, _| {
            observed_ref.lock().unwrap().push(job.id.clone());
            Ok(JobOutcome::success())
        });

        let pool = WorkerPool::new(queue, 2)
            .with_executor(executor)
            .with_lease_ttl_ms(5_000)
            .with_idle_poll_ms(5);
        let drain = pool.drain_handle();
        let counters = pool.counters();
        let handles = pool.spawn();
        // Wait for the one job to complete, then drain.
        let timeout_ms = 2_000;
        let start = std::time::Instant::now();
        loop {
            if counters.succeeded() >= 1 {
                break;
            }
            if start.elapsed().as_millis() as u64 > timeout_ms {
                panic!("timed out waiting for the one job");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        drain.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.await;
        }
        // The observed list contains exactly one entry — the
        // single job ran exactly once across both workers.
        let observed: Vec<String> = observed.lock().unwrap().clone();
        assert_eq!(observed.len(), 1, "exactly one execution: {observed:?}");
        assert_eq!(counters.succeeded(), 1);
    }

    /// A job whose task names no agent of the program (an executor answers
    /// it `Skip`) fails at once, dead-lettered with a reason that names the
    /// task and the commands that requeue or cancel it, whatever retries it
    /// has left, and is told to the report. It is never leased again: once
    /// it was held until its lease ran out and then taken again, forever,
    /// counted only as "skipped".
    #[tokio::test]
    async fn a_job_whose_task_names_no_agent_fails_for_good_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let queue = open_queue(&dir.path().join("queue.db"));
        let job = queue
            .enqueue_typed("nightly", json!([]), None, 3, 0.0, None, None)
            .unwrap();
        let runs = Arc::new(AtomicU64::new(0));
        let runs_ref = runs.clone();
        let executor: JobExecutor = Arc::new(move |_, _| {
            runs_ref.fetch_add(1, Ordering::SeqCst);
            Ok(JobOutcome::Skip)
        });
        let told: Arc<Mutex<Vec<QueueJob>>> = Arc::new(Mutex::new(Vec::new()));
        let told_ref = told.clone();
        let pool = WorkerPool::new(queue.clone(), 1)
            .with_executor(executor)
            // A lease this short ran out between polls, so the old Skip
            // took the job again and again.
            .with_lease_ttl_ms(1)
            .with_idle_poll_ms(5)
            .with_dead_letter_report(Arc::new(move |job| told_ref.lock().unwrap().push(job.clone())));
        let drain = pool.drain_handle();
        let counters = pool.counters();
        let handles = pool.spawn();
        tokio::time::sleep(Duration::from_millis(300)).await;
        drain.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.await;
        }

        assert_eq!(runs.load(Ordering::SeqCst), 1, "the job is tried once, never again");
        assert_eq!((counters.succeeded(), counters.failed(), counters.waiting()), (0, 1, 0));
        let stored = queue.get(&job.id).unwrap().unwrap();
        assert_eq!(stored.status, crate::queue::QueueJobStatus::DeadLettered, "retries left do not matter: {stored:?}");
        assert_eq!(stored.failure_kind.as_deref(), Some("AgentNotDeclared"));
        let reason = stored.failure_fingerprint.clone().unwrap();
        assert!(reason.contains("no agent or action named `nightly`"), "{reason}");
        assert!(reason.contains(&format!("corvid jobs retry --job {}", job.id)), "{reason}");
        assert!(reason.contains(&format!("corvid jobs cancel --job {}", job.id)), "{reason}");
        let told = told.lock().unwrap();
        assert_eq!(told.len(), 1, "the dead-lettered job is told once");
        assert_eq!(told[0].failure_fingerprint.as_deref(), Some(reason.as_str()));
    }

    /// A failed run's message can quote a value it was given. Every secret
    /// the worker's environment names is replaced before the reason is
    /// stored or told to the report. No assertion message shows the reason.
    #[tokio::test]
    async fn a_failed_jobs_reason_is_stored_and_told_with_secrets_replaced() {
        const FAKE: &str = "fake-secret-for-pool-test";
        std::env::set_var("CORVID_POOL_TEST_FAKE_SECRET", FAKE);
        let dir = tempfile::tempdir().unwrap();
        let queue = open_queue(&dir.path().join("queue.db"));
        let job = queue.enqueue_typed("remember", json!([]), None, 0, 0.0, None, None).unwrap();
        let executor: JobExecutor = Arc::new(|_, _| {
            Ok(JobOutcome::Failure {
                failure_kind: "AgentInterpreter".into(),
                failure_fingerprint: format!("the value \"{FAKE}\" breaks the rule"),
                base_delay_ms: 1,
            })
        });
        let told: Arc<Mutex<Vec<QueueJob>>> = Arc::new(Mutex::new(Vec::new()));
        let told_ref = told.clone();
        let pool = WorkerPool::new(queue.clone(), 1)
            .with_executor(executor)
            .with_idle_poll_ms(5)
            .with_dead_letter_report(Arc::new(move |job| told_ref.lock().unwrap().push(job.clone())));
        let drain = pool.drain_handle();
        let handles = pool.spawn();
        tokio::time::sleep(Duration::from_millis(200)).await;
        drain.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.await;
        }
        std::env::remove_var("CORVID_POOL_TEST_FAKE_SECRET");

        let stored = queue.get(&job.id).unwrap().unwrap().failure_fingerprint.unwrap_or_default();
        assert!(!stored.contains(FAKE), "the stored reason holds the secret");
        assert!(stored.contains("<redacted>") && stored.ends_with("breaks the rule"), "the stored reason keeps the rest");
        let told = told.lock().unwrap();
        assert_eq!(told.len(), 1, "the dead-lettered job is told once");
        assert!(!told[0].failure_fingerprint.as_deref().unwrap_or("").contains(FAKE), "the told reason holds the secret");
    }

    /// The record a compiled job run leaves for its worker is the outcome's
    /// JSON form, tagged by `"outcome"`; each kind reads back as itself.
    #[test]
    fn a_job_outcome_has_one_json_form_that_reads_back() {
        let wait = JobOutcome::Wait { until_ms: 60_000, reason: "the batch is running".into() };
        assert_eq!(serde_json::to_value(&wait).unwrap(), json!({"outcome": "wait", "until_ms": 60_000, "reason": "the batch is running"}));
        assert_eq!(serde_json::to_value(JobOutcome::Skip).unwrap(), json!({"outcome": "skip"}));
        for outcome in [
            wait,
            JobOutcome::Skip,
            JobOutcome::Success { output_kind: Some("string".into()), output_fingerprint: Some("sha256:00".into()) },
            JobOutcome::Failure { failure_kind: "PayloadArity".into(), failure_fingerprint: "agent `a` expects 1 arguments; payload supplied 0".into(), base_delay_ms: 1_000 },
        ] {
            let text = serde_json::to_string(&outcome).unwrap();
            assert_eq!(serde_json::from_str::<JobOutcome>(&text).unwrap(), outcome, "{text}");
        }
    }
}

#[cfg(test)]
#[path = "worker_pool_lease_tests.rs"]
mod lease_tests;
