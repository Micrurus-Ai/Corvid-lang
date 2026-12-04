# 2026-12-03: The person who started a run can cancel it

**What shipped (CR-1 of [cancel a run](../docs/proposals/cancel-a-run.md); launch track item 8; agreed by frontend development 2026-12-03).**
- **The endpoint:** `POST /runs/<run>/cancel`, allowed to exactly who may read the run. A session's request needs its CSRF token: `caller_is_starter` now takes the request method, so the POST goes through the CSRF check every session POST takes. Anyone else gets `404`.
- **The contract:** `progress` gains `"cancel": "/runs/{run}/cancel"`, held to the served route by a test.
- **How a run stops:** cancelling reuses the parallel-branch gate.
  - Each watched run gets a root gate, `ArmGate::for_run`, holding the cancel flag its `RunProgress` keeps.
  - Every fan-out the run schedules runs inside that gate.
  - Tool calls already ask their gate before dispatch, and model calls now ask it too.
- **The rule for non-reversible steps:** a branch that dispatched a non-reversible tool runs to its end. The run root is never marked by that crossing, so cancelling still stops every other branch, and the run's own code at its next call. Nothing in flight is interrupted.
- **In-memory runs:** a run asked to stop that did not finish first ends `cancelled`, with status 499 and `{"error": "cancelled", ...}`. One that finished first keeps its result.
- **Durable runs:**
  - a run busy in this process is asked to stop through the registry of busy runs, and answers `202`;
  - a queued or waiting run is cancelled in the queue and ended at once, answering `200`.
- **Found and fixed while building:** a worker could lease a queued run just as it was cancelled, and then run an action already ended `cancelled`. The worker now registers a run as busy and checks whether it ended under the same lock a cancel takes, so one of the two always wins cleanly.
- **Found:** the run protocol (receipt, status, stream) was documented only in proposals. `docs/reference/action-runs.md` now documents all of it, cancelling included.
- **Tests:**
  - the runtime unit test `cancelling_a_run_stops_every_branch_but_one_past_a_non_reversible_step`;
  - the serve test `the_starter_cancels_a_run_and_only_the_item_in_flight_finishes`: `404` for another person, then `202`; the held item completes, the other two are cancelled and never call the model, the run ends `cancelled` with counts (3, 0, 1, 0, 2), and a second cancel answers `200` unchanged;
  - `a_waiting_durable_run_is_cancelled_and_never_runs_again`, across a restart.

**For frontend development:** their progress reader must accept `cancelled` as a run's final state, in the stream and in the status read. They noted that change in their review.
