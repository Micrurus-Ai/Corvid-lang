### A run waits for the streams it left early

**What was wrong.** A program that leaves a streamed prompt early (a `break` out of `for piece in explain(...)`) records that model call when the stream's producer task stops: its `llm.usage` and its result. Dropping the stream only aborted the task, and an aborted task stops when the scheduler next reaches it. On another thread that could be after the run had returned and written `RunCompleted`. The trace then had the call after the run's completion, or not at all when it was read at once.

**How it showed.** `a_stream_left_early_is_recorded_at_a_bound_on_both_tiers` failed on `main` and on a pull request about one run in three, with "one call: left (0, 0)". Behind the test is a real fault: a trace missing a model call cannot be replayed, and the call's cost was never charged to the run it belonged to.

**Fix.** A dropped stream hands its producer's handle to a list, and a run waits for every handle on it before it completes (`settle_abandoned_producers`, called before `end_run` on both entry paths). The record is always in the trace, before the run's completion.

**Decisions.**

- *One list for the process, not one per run.* A stream value has no reference to its run. A run may wait for a producer another run abandoned; it has been told to stop and ends as soon as it is reached. Outside a run the list drops handles that have finished, so it does not grow.
- *Wait, do not record synchronously.* Recording from the stream's `Drop` would need the producer's state on the dropping thread. Waiting keeps the one place that records.

**Proof.** `a_stream_left_early_is_in_the_trace_when_the_run_returns` runs the scenario 300 times on four threads and reads each trace at once. With the fix: 3 runs of 3 pass. Without it: 3 of 3 fail, on a missing usage record or a result after the run's completion. A first version of the test, on one thread, passed without the fix and proved nothing; on one thread the producer is reached in time.

**Not covered.** A stream held in a local until the run ends, or returned by the entry agent, is dropped after the run completes and is not waited for here.

**Coordination.** The Mac session had found the cause and meant to fix it. The owner asked this session to; Mac was told, and was offline.
