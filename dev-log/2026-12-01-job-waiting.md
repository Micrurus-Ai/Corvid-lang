# 2026-12-01: a durable job can wait without holding a worker (batch requests BR-2)

**What shipped.** A new queue state, `provider_wait`. A call that will answer later ends the run with `RuntimeError::JobWaiting { until_ms, reason }`. The VM's job executor turns that into `JobOutcome::Wait`, and the worker pool releases the job with `DurableQueueRuntime::wait_leased`: the lease is cleared, `next_run_ms` is set to the given time, the reason is recorded, and the attempt count stays the same. At that time any worker leases the job again, and the job journal from BR-1 serves every call made before the wait.

**Decisions.**
- The state is named `provider_wait`, not `batch_wait`. A batch is the first user, but any call that answers later (a long-running provider job, a webhook-driven step) needs the same thing. One state, not one per feature.
- Waiting does not use an attempt. A job that waits ten times for a slow batch must not be dead-lettered for it.
- The lease is released, not renewed. A waiting job should cost no worker.

**Found and strengthened.**
- Leasing only re-checked `pending` and `retry_wait` in its SQL, while the eligibility filter was a separate list. The new test caught that a waiting job was eligible but never leased. Both now name `provider_wait`.
- `corvid jobs explain` would have called a waiting job "Unrecognised". It now gives the reason and the time.

**Tests.** `crates/corvid-driver/tests/job_journal.rs` `a_waiting_job_is_released_and_runs_again_at_its_time`: through the real job executor, a job waits, keeps attempts at 0 and has no lease. It is not leased before its time and is leased after it, and its second run finishes without repeating the call made before the wait.

**Next.** BR-3, `with batch`.
