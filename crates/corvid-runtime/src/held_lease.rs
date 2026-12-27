//! Keeping a job's lease while its worker runs it.
//!
//! A lease lasts `ttl_ms`. A job can take longer: a model call alone often
//! does. So whoever leases a job holds it through a [`HeldLease`], which
//! renews the lease every third of its length until the holder lets go.
//! Every worker uses this one: the pool behind `corvid jobs run` and
//! `corvid schedule run`, on the interpreter and with compiled job
//! runners, and `corvid serve`'s durable runs.
//!
//! The heartbeat is a thread of the holder's own process, so it never
//! outlives it: a worker that is killed stops renewing, and the job is
//! leased again once the lease runs out.
//!
//! It is a thread of its own, and not a task of the holder's async
//! runtime, so that a busy process cannot starve it. A runtime whose
//! threads are all occupied runs no timers, and one whose blocking threads
//! are all in use, by the jobs themselves, runs no further blocking call.
//! A renewal waits on neither.
//!
//! A renewal can find the lease gone: another worker took the job after
//! this one was stopped for longer than the lease, or an operator cancelled
//! or drained it. Then the holder is told through its [`LeaseSignal`]. It
//! stops the work where it can, records nothing for the job, and the queue
//! keeps why in the job's audit events (`lease_lost`).

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::queue::DurableQueueRuntime;

/// The shortest wait between two renewals, so a lease of a few
/// milliseconds does not renew in a tight loop.
const SHORTEST_RENEWAL_WAIT_MS: u64 = 10;

/// How long a holder waits between renewals of a lease of `ttl_ms`: a
/// third of it, so two renewals can fail before the lease runs out.
pub fn renewal_wait(ttl_ms: u64) -> Duration {
    Duration::from_millis((ttl_ms / 3).max(SHORTEST_RENEWAL_WAIT_MS))
}

/// A lease on a job, renewed until it is released or dropped.
pub struct HeldLease {
    signal: LeaseSignal,
    stop: Arc<Stop>,
}

/// What ends a heartbeat: set and told when the holder lets go.
#[derive(Default)]
struct Stop {
    stopped: Mutex<bool>,
    told: Condvar,
}

impl Stop {
    /// Wait `wait`, or less when the holder lets go. `true` when it did.
    fn stopped_within(&self, wait: Duration) -> bool {
        let stopped = self.stopped.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (stopped, _) = self.told.wait_timeout_while(stopped, wait, |stopped| !*stopped).unwrap_or_else(|poisoned| poisoned.into_inner());
        *stopped
    }
}

/// What the work running under a lease watches: whether the lease was
/// lost. Cloned freely; every clone sees the same answer.
#[derive(Clone)]
pub struct LeaseSignal {
    lost: watch::Receiver<bool>,
}

impl LeaseSignal {
    /// Whether the holder no longer holds the lease.
    pub fn is_lost(&self) -> bool {
        *self.lost.borrow()
    }

    /// Returns when the lease is lost, and never while it is held: race the
    /// work against it to stop the work.
    pub async fn lost(&self) {
        let mut lost = self.lost.clone();
        if lost.wait_for(|lost| *lost).await.is_err() {
            // The lease was released, held to the end.
            std::future::pending::<()>().await;
        }
    }
}

impl HeldLease {
    /// Keep the lease `owner` holds on job `job_id` of `queue`, taken a
    /// moment ago for `ttl_ms`.
    pub fn keep(queue: Arc<DurableQueueRuntime>, job_id: impl Into<String>, owner: impl Into<String>, ttl_ms: u64) -> Self {
        let (job_id, owner) = (job_id.into(), owner.into());
        let (tell, lost) = watch::channel(false);
        let stop = Arc::new(Stop::default());
        let heartbeat = {
            let (stop, tell) = (stop.clone(), tell.clone());
            move || {
                let every = renewal_wait(ttl_ms);
                // A renewal that could not be asked (the database is busy)
                // is asked again sooner.
                let again = (every / 4).max(Duration::from_millis(1));
                let mut confirmed = Instant::now();
                let mut wait = every;
                while !stop.stopped_within(wait) {
                    match queue.renew_lease(&job_id, &owner, ttl_ms) {
                        Ok(true) => {
                            confirmed = Instant::now();
                            wait = every;
                        }
                        Ok(false) => {
                            let _ = queue.record_lease_lost(&job_id, &owner);
                            let _ = tell.send(true);
                            return;
                        }
                        // The queue could not be asked. Once a whole lease
                        // has passed since the last renewal, the lease has
                        // run out and another worker may hold the job.
                        Err(_) if confirmed.elapsed() >= Duration::from_millis(ttl_ms) => {
                            let _ = tell.send(true);
                            return;
                        }
                        Err(_) => wait = again,
                    }
                }
            }
        };
        // A process that cannot start the thread cannot keep the lease. The
        // holder is told it is lost, so the work stops and is not recorded,
        // and the job runs again when the lease runs out: never a job that
        // runs on unrenewed and is then run twice.
        if std::thread::Builder::new().name("corvid-lease".to_string()).spawn(heartbeat).is_err() {
            let _ = tell.send(true);
        }
        Self { signal: LeaseSignal { lost }, stop }
    }

    /// What the work under this lease watches.
    pub fn signal(&self) -> LeaseSignal {
        self.signal.clone()
    }

    /// Stop renewing. `true` when the lease was lost while it was kept:
    /// the job is not the holder's to complete, fail or release.
    pub fn release(self) -> bool {
        self.signal.is_lost()
    }
}

impl Drop for HeldLease {
    /// The heartbeat ends within a moment of its holder letting go. It is
    /// not waited for: a renewal already asked finishes by itself, and
    /// changes nothing once the job is no longer leased to this holder.
    fn drop(&mut self) {
        *self.stop.stopped.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
        self.stop.told.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::QueueJobStatus;

    fn queue_with_job() -> (Arc<DurableQueueRuntime>, String) {
        let queue = Arc::new(DurableQueueRuntime::open_in_memory().unwrap());
        let job = queue.enqueue("long", serde_json::json!([]), 0, 0.0, None, None).unwrap();
        (queue, job.id)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_held_lease_outlasts_its_length_and_ends_when_released() {
        let (queue, job) = queue_with_job();
        // Lengths in seconds, so a loaded machine that runs this late by
        // a second still renews in time.
        queue.lease_next("first", 1_500).unwrap().expect("leased");
        let held = HeldLease::keep(queue.clone(), job.clone(), "first", 1_500);
        tokio::time::sleep(Duration::from_millis(4_000)).await;
        assert!(queue.lease_next("second", 1_500).unwrap().is_none(), "the lease is still held after more than two of its lengths");
        assert!(!held.release(), "it was never lost");
        // Renewal stops with the holder: the lease runs out and is taken.
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        let taken = queue.lease_next("second", 1_500).unwrap().expect("leased again once it ran out");
        assert_eq!(taken.lease_owner.as_deref(), Some("second"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_holder_is_told_when_its_lease_is_gone_and_the_queue_keeps_why() {
        let (queue, job) = queue_with_job();
        queue.lease_next("first", 90).unwrap().expect("leased");
        // Another worker takes the job as if `first` had been stopped for
        // longer than the lease.
        queue.lease_next_at("second", 60_000, crate::tracing::now_ms() + 1_000).unwrap().expect("taken");
        let held = HeldLease::keep(queue.clone(), job.clone(), "first", 90);
        let signal = held.signal();
        assert!(!signal.is_lost());
        tokio::time::timeout(Duration::from_secs(5), signal.lost()).await.expect("the holder is told");
        assert!(held.release());
        let stored = queue.get(&job).unwrap().unwrap();
        assert_eq!((stored.status, stored.lease_owner.as_deref()), (QueueJobStatus::Leased, Some("second")), "the new holder is untouched");
        let events = queue.job_audit_events(&job).unwrap();
        let event = events.iter().find(|event| event.event_kind == "lease_lost").expect("recorded");
        assert_eq!(event.actor, "first");
        assert!(event.reason.as_deref().unwrap_or("").contains("`second`"), "{:?}", event.reason);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_cancelled_job_is_lost_to_its_holder() {
        let (queue, job) = queue_with_job();
        queue.lease_next("first", 90).unwrap().expect("leased");
        let held = HeldLease::keep(queue.clone(), job.clone(), "first", 90);
        queue.cancel(&job).unwrap();
        tokio::time::timeout(Duration::from_secs(5), held.signal().lost()).await.expect("the holder is told");
        let events = queue.job_audit_events(&job).unwrap();
        let reason = events.iter().find(|event| event.event_kind == "lease_lost").and_then(|event| event.reason.clone()).unwrap_or_default();
        assert!(reason.contains("canceled"), "{reason}");
    }

    /// A busy process must not starve the heartbeat. Here the only thread
    /// of the holder's runtime is blocked for more than two lease lengths;
    /// the lease is still held at the end.
    #[tokio::test]
    async fn a_lease_is_kept_while_its_holders_runtime_is_blocked() {
        let (queue, _job) = queue_with_job();
        queue.lease_next("first", 1_500).unwrap().expect("leased");
        let held = HeldLease::keep(queue.clone(), _job.clone(), "first", 1_500);
        std::thread::sleep(Duration::from_millis(4_000));
        assert!(queue.lease_next("second", 1_500).unwrap().is_none(), "the lease was kept though the runtime's thread was blocked");
        assert!(!held.release());
    }

    #[test]
    fn a_lease_is_renewed_every_third_of_its_length() {
        assert_eq!(renewal_wait(60_000), Duration::from_secs(20));
        assert_eq!(renewal_wait(1), Duration::from_millis(SHORTEST_RENEWAL_WAIT_MS));
    }
}
