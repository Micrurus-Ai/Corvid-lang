# 2026-12-01: durable action runs are enqueued, run as their person, and read after a restart (DR-2)

**What shipped.**
- **Admission:** `Prefer: respond-async` on a durable action enqueues the run in serve's own durable queue (`durable_runs/` under `CORVID_SERVE_DATA_DIR`). Its input is kept as the action's public JSON, and its run, job, action, person, tenant and activity record are bound in a store beside the queue. The receipt is the same `202` every run receipt is.
- **The worker:** serve's own worker leases a ready run and renews the lease while the run is busy. Before each run it reloads the person by id and reads their roles fresh through `authorize_actor`; if they lost the action's permission, the run ends `failed` with `access_revoked`. It then runs the action through `run_admitted`, the path every call takes, inside the job, so the job journal and `with batch` apply. A wait releases the job, and an end records the reply and a fixed `expires_at_ms`.
- **Reading:** `GET /runs/<run>` falls back from the in-memory runs to the persisted ones, under the same reader rule (`reader_is_starter`, now shared). The states are `queued`, `running`, `waiting` (the provider's reason, its counts or `null`, and `next_check_ms` as an absolute time), `succeeded` and `failed`.
- **Retention:** a run past its retention is unavailable to everyone alike.
- **Testing:** the test stand-in (`CORVID_TEST_MOCK_LLM`) has a batch API, so a served app's durable runs can be tested whole without a provider.

**Found and strengthened.**
- A queue lease was never renewed, so a run longer than its lease could be run twice. `DurableQueueRuntime::renew_lease` now extends it, for its holder only (own commit).
- The reader rule for runs lived inside the transient-run lookup. It is now one function, `reader_is_starter`, for transient and durable runs alike.
- `run_admitted` kept its signature. Its body is `run_with`, which can run inside a durable job and reports a wait instead of a failure.

**Filed.** A declared number of durable runs at once; retrying a failed durable run by the agent's `@retry`.

**Tests.** `crates/corvid-cli/tests/serve_durable_runs.rs`:
- frontend's acceptance without the stream: one POST, waiting with no counts, then `0 of 1`, the same after a restart, then the typed result with an expiry that a read does not move, and another person gets `404`;
- a person who loses the permission while their run waits stops the run with `access_revoked`.

Also `renew_lease` and the input round trip.

**Next.** DR-3: the progress stream for a durable run, with IDs increasing across restarts.
