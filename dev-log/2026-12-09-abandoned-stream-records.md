### A stream left early is recorded before its run completes

**Why.** `a_stream_left_early_is_recorded_at_a_bound_on_both_tiers` failed in CI on main and on Desktop's #379. The trace it read held no `LlmResult` and no `llm.usage` for the abandoned call. The cause was real, not the test. When an interpreter stream is let go, its producer task is aborted, and the provider stream's record (SB-1) is written when that task is dropped. That happens whenever tokio processes the cancellation, which can be after the run has returned. A test that read the trace at once raced it. A process that exited at once could lose the record entirely, and then the run would not replay, the failure SB-1 and the 2026-12-06 fix exist to prevent.

**What changed.**
- A stream's producer is kept as its `JoinHandle`, not only an abort handle.
- A stream let go aborts its producer and files the handle among the abandoned producers.
- Before a run completes (`run_configured`, `run_agent_stepping`), `settle_abandoned_streams` waits for each abandoned producer to finish being cancelled. So the trace and usage ledger a run leaves hold every abandoned call when it returns.

**Proof.** `a_stream_left_early_is_recorded_before_its_run_completes` runs on a single-threaded runtime, where a cancellation runs only when something yields, so the race shows every time. Without the fix it fails on its first attempt with exactly CI's symptom, `(0, 0)` against `(1, 1)`. With the fix it passes. The answer is longer than the interpreter's 16-piece read-ahead, so the producer is mid-answer when the loop leaves. With a short answer the producer finishes first, and the test could not catch the race.
