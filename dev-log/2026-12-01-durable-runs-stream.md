# 2026-12-01: a durable run's progress stream (DR-3)

**What shipped.** `GET /runs/<run>/progress` for a durable run. Each run in the store has a revision, which the worker raises when the run starts running, waits again, or ends. The stream sends the current snapshot first, then one per new revision, with the revision as its event ID. The final snapshot carries `succeeded` or `failed`, and the stream closes. A snapshot carries the state and what the run waits on; the result stays on the status URL.

**Decisions.**
- **The event ID is the stored revision,** not a counter in memory. So IDs keep increasing across restarts, and a page that reconnects accepts the first snapshot after one, as frontend asked.
- **The stream reads the store once a second** instead of being told of changes. A durable run changes a few times an hour, and the same once-a-second read rechecks access while idle, as the transient stream does.

**Tests.** `serve_durable_runs` `a_durable_runs_stream_keeps_increasing_ids_across_a_restart_and_closes_at_the_end`:
- the waiting snapshot comes first;
- after a restart the reconnect's ID is at least the last one;
- each later ID is higher;
- the final snapshot is `succeeded` without the result, then the stream closes.

**Next.** DR-4: the tour demo, the invention entry and the proof row for `with batch` and durable runs.
