# 2026-12-01: a durable run that does not finish is retried as `@retry` says

**What shipped.**
- A durable action run is enqueued with its agent's `@retry(max_attempts: N)` as N - 1 retries.
- A run that did not finish, because the outcome was an error rather than the action's answer, is released with `DurableQueueRuntime::fail_leased_with` and waits its declared backoff: linear, base times attempts, or exponential, base times 2^(attempts-1). Its journal spares every call the failed attempt made.
- A declared error result is the action's answer, and is final.
- Without `@retry` the run is tried once.
- While it waits to retry, the run reads `queued`.

**Found and strengthened.** `@retry` was parsed and lowered into the IR, but nothing read it; the book called the enqueue-time use a follow-up. Durable action runs now read it. `corvid jobs enqueue` still takes its retries from flags (still tracked). The queue gained `fail_leased_with`, an exact per-attempt delay, because its own backoff was linear only.

**Tests.** `serve_durable_runs` `a_durable_run_that_fails_to_run_is_retried_as_its_retry_says`: a division by zero before the batch prompt makes 3 attempts under `@retry(max_attempts: 3, backoff: linear 10)` and 1 without, then ends `failed`.
