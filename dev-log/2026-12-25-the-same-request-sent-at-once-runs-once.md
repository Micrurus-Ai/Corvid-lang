# The same request sent at the same moment runs once: shared part and the serve half

Market-readiness item 371, found with #1267 (item 349). Proposal: `docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`, section "The same request sent at the same moment runs once".

## What was wrong

Since 349, a request asked again while its approval waits joins it before running. Two of the same request sent at the same moment both start before either waits, so both passed that check, both ran their work before the `approve` (the ledger row was written twice), and only at the `approve` did the second join the first.

## What changed

- **Shared, in `corvid-runtime`:**
  - `approval_queue/running.rs`: a table `approval_requests_running` (tenant, request identity, runner, run, since), one row per request running. `ApprovalQueueRuntime::start_run` does, in one `IMMEDIATE` transaction: the join (`join_tx`, the same function the join at the `approve` and `join_waiting` use); otherwise reserve the request for this run, unless a run of it holds the row and its runner is alive. `end_run` removes the row of one run only.
  - `request_run.rs`: `request_run::start(&QueueApprover, &Arc<ApprovalDecider>, data_dir)` returns `Run(Option<StartedRun>)`, `Stop(ApprovalQueued | ApprovalFailed)` or `Wait`. `StartedRun` removes its row when dropped. `ASK_AGAIN_AFTER` (20 ms) is how long a waiting request waits before it starts again.
  - `QueueApprover::for_run` (crate-only) hands `request_run` the queue, requester, identity and a trace id.
- **`corvid serve`:** `run_route::start_or_join` (replacing `joined_before_it_runs`) loops on `request_run::start` with `tokio::time::sleep` while told to wait. Routes and actions keep the `StartedRun` until the end of the function that answers the request, so the row goes only after the outcome, the held request and the activity record are written. The runner is the server's own `ApprovalDecider` (`state.decider`), and liveness is checked under `state.approvals_dir`.

## Decisions

- **Reserve in the queue's store, not in memory.** A built server runs one process per request, and two `corvid serve` processes may share a data directory. The store is what they share, and the join already lives there, so join and reserve are one transaction and cannot interleave.
- **The runner is the `ApprovalDecider`.** It already names a process by a lock file another process can test. No second liveness scheme.
- **Wait, then join; do not refuse.** The second request is the same request. It gets the first one's `202` once the first reaches its `approve`. If the first ended without reaching one, the second then runs, as a request sent a moment later would.
- **Rows of this process's own runner count as alive.** Several requests run at once in one `corvid serve`, all under one runner name; a row is only ever left behind by this process if `end_run` itself fails, which is logged.

## How the reservation is bounded and released

- At most one row per (tenant, request identity) running; the primary key holds it.
- **Ended with a value, an error, a refusal, or a queued approval:** the `StartedRun` is dropped when the route's or action's function returns, which removes the row.
- **Caller hung up / server stopped waiting:** the request's future is dropped, and with it the `StartedRun`.
- **A panic in the handler:** unwinding drops it.
- **Process killed or restarted:** the row stays, naming a runner whose lock file is no longer held. The next run of the same request finds the runner gone (`ApprovalDecider::is_alive`) and takes the row over (`insert or replace`); the old run's `end_run`, if it ever came, removes only its own run.
- **`end_run` fails (the store fails):** said on stderr; the row stays until the process ends, then is taken over as above.
- **A queue in memory (no data directory):** the rows die with the process.

## Tested

- `the_same_request_sent_at_once_does_its_work_before_the_approval_once` (in `crates/corvid-cli/tests/an_approval_does_what_comes_before_it_once.rs`), on `corvid serve`: two identical requests sent together through a barrier, to a ledger whose work before its first `approve` takes long enough for both to overlap. Seen failing without the fix, passing with it. See the PR for the run.
- Runtime unit tests: `request_run::tests` (3: the second waits and then joins the first's approval; a run that ends lets the next run; a run left by a process that is gone is taken over), `approval_queue::running::tests` (2), and the existing `queue_approver` tests.

## Not built

The built server's half (Mac). Its handler process should call `request_run::start` in place of `QueueApprover::join_waiting` in `corvid_route_join_waiting`, with a runner made for the request (`ApprovalDecider::open(data_dir)`), loop with `std::thread::sleep(ASK_AGAIN_AFTER)` while told to wait, and keep the `StartedRun` until the request is answered. Then set `BUILT_SERVER_RESERVES_A_RUN = true` in the test.
