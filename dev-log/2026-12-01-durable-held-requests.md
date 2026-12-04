# 2026-12-01: A request held for approval survives a restart (durable held requests HR-1)

**What was wrong.** A request that reached `approve` had its approval queued durably under `CORVID_SERVE_DATA_DIR`, but the request itself, its agent and arguments, lived only in the serve process. After a restart, a deploy or a crash, the approval was still pending, and approving it answered `409 no_pending_invocation`. Every app with an irreversible write hit this on its first deploy.

**What shipped.**
- **`serve_cmd::held_requests`** stores a held request beside the approval queue in `held_requests.sqlite`. Each argument is written in its lossless encoding (`corvid_vm::value_to_json`) and read back against the agent's current parameter types. The route's own records (`path`, `query`, the caller) are rebuilt field by field. Without a data directory the store is in memory, as the approval queue is.
- **A program that changed since the hold does not run the old request:** if the agent is gone or its parameters no longer read the stored arguments, the answer is `409 held_request_changed`.
- **Serve refuses to start with a data directory if an approval-gated route or action has a parameter that cannot be stored faithfully,** naming it: a `Secret`, whose encoding is the redaction marker, or an upload. This is earlier and stricter than the proposal's `422` at hold time, which would have left a queued approval with nothing to run.
- **The four touch points** read the store: hold, approve, retry error and deny. `PendingInvocation` is gone.
- **Tests:**
  - `serve_held_requests::an_approval_decided_after_a_restart_runs_the_request_it_held` (hold, stop serve, start it again, approve, and the result comes back);
  - `a_held_request_the_program_no_longer_reads_does_not_run`;
  - a unit test of which parameter types cannot be held.

**Still to come.** HR-2 re-checks the requester's authority at approve time and warns at startup when a program can reach `approve` with no data directory. HR-3 deletes a held request when its approval expires.
