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
/// Longer than the whole test may take, so no lease runs out in it.
const LEASE_MS: u64 = 600_000;

/// Six workers lease from a queue of `email` jobs with room for one at a
/// time, as fast as they can, until it is empty. Each counts itself busy
/// while it holds a job. Never is more than one busy.
fn never_more_than_the_limit(connection_of: impl Fn(usize) -> Arc<DurableQueueRuntime>) {
    // Every worker's connection is open before any of them leases: this
    // test is about leasing, not about opening a queue others are busy in.
    let connections: Vec<_> = (0..WORKERS).map(connection_of).collect();
    let first = connections[0].clone();
    first.set_task_concurrency_limit("email", 1).unwrap();
    for _ in 0..JOBS {
        first.enqueue("email", serde_json::json!([]), 0, 0.0, None, None).unwrap();
    }
    let busy = Arc::new(AtomicUsize::new(0));
    let most_busy = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = connections
        .into_iter()
        .enumerate()
        .map(|(index, queue)| {
            let (busy, most_busy, done) = (busy.clone(), most_busy.clone(), done.clone());
            std::thread::spawn(move || {
                let worker = format!("worker-{index}");
                let started = Instant::now();
                while done.load(Ordering::SeqCst) < JOBS && started.elapsed() < Duration::from_secs(180) {
                    // No job to take, or a database too busy to answer:
                    // ask again in a moment, as an idle worker does. Asking
                    // with no pause keeps the holder from writing at all on
                    // a loaded machine.
                    let Ok(Some(job)) = queue.lease_next(worker.as_str(), LEASE_MS) else {
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    };
                    most_busy.fetch_max(busy.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(1));
                    busy.fetch_sub(1, Ordering::SeqCst);
                    // Completing can be refused by a busy database, and can
                    // be written and then fail to read the job back; it is
                    // asked until the job is recorded as done.
                    while queue.complete_leased(&job.id, &worker, None, None).is_err() {
                        match queue.get(&job.id) {
                            Ok(Some(stored)) if stored.status == QueueJobStatus::Succeeded => break,
                            Ok(Some(stored)) => assert_eq!(stored.lease_owner.as_deref(), Some(worker.as_str()), "the job is its holder's to complete"),
                            _ => {}
                        }
                        std::thread::sleep(Duration::from_millis(1));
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
