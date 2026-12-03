# 2026-12-03: A durable run shows its fan-out progress, across restarts

**What shipped (FP-4 of [live fan-out progress](../docs/proposals/live-fan-out-progress.md); launch track item 8).**
- **The gap:** a durable run, an action that reaches a `with batch` prompt, already used the same receipt, `GET /runs/<run>` and progress stream as an in-memory run, but always reported `"groups": []`. A page following a durable fan-out saw that it waited, but not how many of its items were done.
- **Feeding progress:** each time a durable run runs, it gets a `RunProgress`, the observer in-memory runs use.
- **Keeping it:** a recorder stores the groups in the run's new `progress_groups` column, added to existing stores on open. It gathers changes for 250 ms per write, so a large group costs a few writes a second. It writes once more when the run stops, waits or ends.
  - Each write raises the run's revision, which is the SSE event id, so the stream and a page that reconnects see each change in order across restarts.
- **Never backwards:** a durable run that runs again, after a restart, a provider wait or a retry, replays from its journal, so its live groups start from pending. `run_progress::merge_forward` keeps, per group, whichever snapshot has more branches completed. A page that reopens never sees its counts fall.
- **Found by the new test:** a run that waits on a provider stops by unwinding, which ended every unfinished branch as `errored` and closed the group. A page would have shown "2 errored" for a run that was only waiting.
  - Until a run ends, `run_progress::in_flight` counts a branch as finished only once it completed, and keeps a group that closed by unwinding open.
  - A run that ends stores its final snapshot exactly, so real errors show then.
  - This is sound because a branch that truly fails ends the durable run.
- **Tests:**
  - the runtime unit test `merging_forward_never_lowers_a_groups_count`;
  - the serve test `a_durable_runs_fan_out_is_kept_across_a_restart_and_never_goes_back`: a durable `parallel for` over two items shows its group while waiting, the same group after a restart, never fewer ended, and both branches completed and the group closed at the end, with the typed result.

**Three tiers.**
- **Backend:** one observer for both run kinds, persisted for durable ones.
- **Frontend:** the progress view the frontend built for in-memory runs now works for overnight batch runs with no change, because the shape is the same.
- **AI:** an assistant following a run it started reads the same counts after the server restarts.

**Remains:** FP-5 (native fan-out under `corvid serve`, which waits until serve can run native code) and cancelling a whole run.
