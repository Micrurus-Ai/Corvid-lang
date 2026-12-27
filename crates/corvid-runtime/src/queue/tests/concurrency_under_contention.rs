//! A declared concurrency limit holds when workers lease at the same
//! moment. The count of busy jobs and the lease that adds to it are one
//! transaction, so two workers can never both read "one free" and both
//! take it: not connections of several processes on one queue, and not
//! threads of one process.

use super::*;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

const JOBS: usize = 200;
const WORKERS: usize = 6;

/// Six workers lease from a queue of `email` jobs with room for one at a
/// time, as fast as they can, until it is empty. Each counts itself busy
/// while it holds a job. Never is more than one busy.
fn never_more_than_the_limit(connection_of: impl Fn(usize) -> Arc<DurableQueueRuntime>) {
    let first = connection_of(0);
    first.set_task_concurrency_limit("email", 1).unwrap();
    for _ in 0..JOBS {
        first.enqueue("email", serde_json::json!([]), 0, 0.0, None, None).unwrap();
    }
    let busy = Arc::new(AtomicUsize::new(0));
    let most_busy = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (0..WORKERS)
        .map(|index| {
            let (queue, busy, most_busy, done) = (connection_of(index), busy.clone(), most_busy.clone(), done.clone());
            std::thread::spawn(move || {
                let worker = format!("worker-{index}");
                let started = Instant::now();
                while done.load(Ordering::SeqCst) < JOBS && started.elapsed() < Duration::from_secs(180) {
                    // A database too busy to answer is asked again.
                    let Ok(Some(job)) = queue.lease_next(worker.as_str(), 60_000) else { continue };
                    most_busy.fetch_max(busy.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(1));
                    busy.fetch_sub(1, Ordering::SeqCst);
                    while queue.complete_leased(&job.id, &worker, None, None).is_err() {
                        assert!(queue.holds_lease(&job.id, &worker).unwrap_or(true), "the job is its holder's to complete");
                    }
                    done.fetch_add(1, Ordering::SeqCst);
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    assert_eq!(done.load(Ordering::SeqCst), JOBS, "every job ran");
    assert_eq!(most_busy.load(Ordering::SeqCst), 1, "the limit is one `email` job at a time");
}

#[test]
fn connections_leasing_together_never_exceed_a_concurrency_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("queue.db");
    never_more_than_the_limit(|_| Arc::new(DurableQueueRuntime::open(&path).unwrap()));
}

#[test]
fn workers_of_one_process_leasing_together_never_exceed_a_concurrency_limit() {
    let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
    never_more_than_the_limit(|_| queue.clone());
}
