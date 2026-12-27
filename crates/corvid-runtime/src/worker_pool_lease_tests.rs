//! A job that runs longer than its lease is still run once: its worker
//! keeps the claim while it works, and a worker that loses the claim
//! records nothing.

use super::*;
use crate::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use std::sync::Mutex;

fn open_queue(path: &std::path::Path) -> Arc<DurableQueueRuntime> {
    Arc::new(DurableQueueRuntime::open(path).unwrap())
}

/// A lease of 2 s, a job of 5 s, two workers. Once the second worker took
/// the job when the first lease ran out: the work was done twice and the
/// first worker's result was refused.
///
/// The lengths are seconds, not milliseconds, on purpose. A renewal is due
/// every third of the lease, so the heartbeat may run late by more than a
/// second before a lease lapses, which a machine running a thousand other
/// tests at once does not do. With a lease of 300 ms it did, and losing the
/// job then is what a lapsed lease means.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_job_longer_than_its_lease_runs_once_and_keeps_its_result() {
    let dir = tempfile::tempdir().unwrap();
    let queue = open_queue(&dir.path().join("queue.db"));
    let job = queue.enqueue_typed("long", json!([]), None, 3, 0.0, None, None).unwrap();
    let runs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let runs_ref = runs.clone();
    let executor: JobExecutor = Arc::new(move |job, _| {
        runs_ref.lock().unwrap().push(job.lease_owner.clone().unwrap_or_default());
        std::thread::sleep(Duration::from_millis(5_000));
        Ok(JobOutcome::Success { output_kind: Some("string".into()), output_fingerprint: Some("sha256:first".into()) })
    });
    let pool = WorkerPool::new(queue.clone(), 2).with_executor(executor).with_lease_ttl_ms(2_000).with_idle_poll_ms(20);
    let drain = pool.drain_handle();
    let counters = pool.counters();
    let handles = pool.spawn();
    // The workers drain once the job is recorded, however long that takes.
    let waited = std::time::Instant::now();
    while counters.total() + counters.lost() == 0 && waited.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    drain.store(true, Ordering::SeqCst);
    for handle in handles {
        let _ = handle.await;
    }

    let runs = runs.lock().unwrap().clone();
    assert_eq!(runs.len(), 1, "the job ran once, by one worker: {runs:?}");
    assert_eq!((counters.succeeded(), counters.failed(), counters.waiting()), (1, 0, 0));
    let stored = queue.get(&job.id).unwrap().unwrap();
    assert_eq!(stored.status, QueueJobStatus::Succeeded, "{stored:?}");
    assert_eq!(stored.attempts, 1, "{stored:?}");
    assert_eq!(stored.output_fingerprint.as_deref(), Some("sha256:first"));
}

/// A worker that lost its lease (here another worker takes the job as if
/// this one had been stopped for longer than the lease) is told, so its
/// work stops; what it returns is not recorded, the job stays the new
/// holder's, and the pool says why.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_worker_that_lost_its_lease_stops_and_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let queue = open_queue(&dir.path().join("queue.db"));
    let job = queue.enqueue_typed("long", json!([]), None, 3, 0.0, None, None).unwrap();
    let stopped_early = Arc::new(AtomicBool::new(false));
    let stopped_ref = stopped_early.clone();
    let running = Arc::new(AtomicBool::new(false));
    let running_ref = running.clone();
    let executor: JobExecutor = Arc::new(move |_, lease| {
        running_ref.store(true, Ordering::SeqCst);
        let started = std::time::Instant::now();
        while started.elapsed() < Duration::from_secs(60) {
            if lease.is_lost() {
                stopped_ref.store(true, Ordering::SeqCst);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(JobOutcome::success())
    });
    let told: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let told_ref = told.clone();
    let pool = WorkerPool::new(queue.clone(), 1)
        .with_executor(executor)
        .with_lease_ttl_ms(150)
        .with_idle_poll_ms(20)
        .with_lease_lost_report(Arc::new(move |job, why| told_ref.lock().unwrap().push((job.to_string(), why.to_string()))));
    let drain = pool.drain_handle();
    let counters = pool.counters();
    let handles = pool.spawn();
    let waited = std::time::Instant::now();
    while !running.load(Ordering::SeqCst) {
        assert!(waited.elapsed() < Duration::from_secs(60), "the worker took the job");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // The pool drains after this job, so it does not lease another.
    drain.store(true, Ordering::SeqCst);
    let taken = queue.lease_next_at("another-worker", 60_000, crate::tracing::now_ms() + 1_000).unwrap().expect("taken");
    assert_eq!(taken.id, job.id);
    for handle in handles {
        tokio::time::timeout(Duration::from_secs(30), handle).await.expect("the worker stops soon after its lease is gone").unwrap();
    }

    assert!(stopped_early.load(Ordering::SeqCst), "the work was told to stop");
    assert_eq!((counters.succeeded(), counters.failed(), counters.waiting(), counters.lost()), (0, 0, 0, 1));
    let stored = queue.get(&job.id).unwrap().unwrap();
    assert_eq!((&stored.status, stored.lease_owner.as_deref(), stored.attempts), (&QueueJobStatus::Leased, Some("another-worker"), 0), "{stored:?}");
    let told = told.lock().unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, job.id);
    assert!(told[0].1.contains("`another-worker` took the job"), "{told:?}");
}

/// Renewal does not outlive the worker: one stopped in the middle of a job
/// (as a killed process is) renews no more, and the job is leased again
/// once its lease runs out.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stopped_workers_job_is_leased_again_after_its_lease() {
    let dir = tempfile::tempdir().unwrap();
    let queue = open_queue(&dir.path().join("queue.db"));
    let job = queue.enqueue_typed("long", json!([]), None, 3, 0.0, None, None).unwrap();
    let running = Arc::new(AtomicBool::new(false));
    let running_ref = running.clone();
    let executor: JobExecutor = Arc::new(move |_, _| {
        running_ref.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(4_000));
        Ok(JobOutcome::success())
    });
    // Lengths in seconds, so a loaded machine cannot lapse the lease.
    let pool = WorkerPool::new(queue.clone(), 1).with_executor(executor).with_lease_ttl_ms(1_500).with_idle_poll_ms(20);
    let handles = pool.spawn();
    let waited = std::time::Instant::now();
    while !running.load(Ordering::SeqCst) {
        assert!(waited.elapsed() < Duration::from_secs(60), "the worker took the job");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert!(queue.lease_next("next", 1_500).unwrap().is_none(), "held while its worker runs it, past the lease's length");
    for handle in &handles {
        handle.abort();
    }
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let again = queue.lease_next("next", 1_500).unwrap().expect("leased again once the lease ran out");
    assert_eq!(again.id, job.id);
}

/// A lease names one holder: the workers of two pools on one queue, as two
/// `corvid jobs run` processes are, never share a name, so one cannot
/// complete or renew a job the other took.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_pools_on_one_queue_never_share_a_workers_name() {
    let dir = tempfile::tempdir().unwrap();
    let queue = open_queue(&dir.path().join("queue.db"));
    for _ in 0..2 {
        queue.enqueue_typed("long", json!([]), None, 0, 0.0, None, None).unwrap();
    }
    let owners: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut handles = Vec::new();
    let mut drains = Vec::new();
    for _ in 0..2 {
        let owners_ref = owners.clone();
        // Each pool holds its job until both pools hold one, so neither
        // can take both however the machine schedules them.
        let executor: JobExecutor = Arc::new(move |job, _| {
            owners_ref.lock().unwrap().push(job.lease_owner.clone().unwrap_or_default());
            let waited = std::time::Instant::now();
            while owners_ref.lock().unwrap().len() < 2 && waited.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(JobOutcome::success())
        });
        let pool = WorkerPool::new(queue.clone(), 1).with_executor(executor).with_idle_poll_ms(10);
        drains.push(pool.drain_handle());
        handles.extend(pool.spawn());
    }
    let waited = std::time::Instant::now();
    while owners.lock().unwrap().len() < 2 && waited.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    for drain in drains {
        drain.store(true, Ordering::SeqCst);
    }
    for handle in handles {
        let _ = handle.await;
    }
    let owners = owners.lock().unwrap().clone();
    assert_eq!(owners.len(), 2, "{owners:?}");
    assert!(owners.iter().all(|owner| owner.starts_with("worker-0-")), "{owners:?}");
    assert_ne!(owners[0], owners[1], "each pool's first worker has its own name");
}

/// A busy process must not starve the heartbeat. Here the runtime has one
/// thread for blocking work and the job is using it, so nothing else that
/// needs one can run; the job's lease is still kept for more than two of
/// its lengths.
#[test]
fn a_lease_is_kept_when_the_job_uses_the_only_blocking_thread() {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).max_blocking_threads(1).enable_all().build().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let queue = open_queue(&dir.path().join("queue.db"));
    queue.enqueue_typed("long", json!([]), None, 3, 0.0, None, None).unwrap();
    let started = Arc::new(AtomicBool::new(false));
    let started_ref = started.clone();
    let executor: JobExecutor = Arc::new(move |_, _| {
        started_ref.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(5_000));
        Ok(JobOutcome::success())
    });
    let pool = WorkerPool::new(queue.clone(), 1).with_executor(executor).with_lease_ttl_ms(1_500).with_idle_poll_ms(20);
    let drain = pool.drain_handle();
    let counters = pool.counters();
    let handles = runtime.block_on(async { pool.spawn() });
    let waited = std::time::Instant::now();
    while !started.load(Ordering::SeqCst) {
        assert!(waited.elapsed() < Duration::from_secs(60), "the job started");
        std::thread::sleep(Duration::from_millis(10));
    }
    drain.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(4_000));
    assert!(queue.lease_next("another-worker", 1_500).unwrap().is_none(), "the lease was kept while the job held the only blocking thread");
    runtime.block_on(async {
        for handle in handles {
            let _ = handle.await;
        }
    });
    assert_eq!((counters.succeeded(), counters.failed(), counters.lost()), (1, 0, 0));
}
