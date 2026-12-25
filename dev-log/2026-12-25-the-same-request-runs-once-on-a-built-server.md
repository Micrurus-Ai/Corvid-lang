# The same request sent at the same moment runs once on a built server

Market-readiness item 371, the built server's half. The shared part and the `corvid serve` half landed in #1314 (dev-log `2026-12-25-the-same-request-sent-at-once-runs-once.md`).

## What was wrong

A server built with `corvid build --target=server` runs one process per request. Before its handler ran, `corvid_route_join_waiting` asked only whether the same request already waited for approval (`QueueApprover::join_waiting`). Two of the same request sent together both started before either waited, so both ran their work before the `approve`, and both kept a record of it.

## What changed

`corvid_route_join_waiting` (`crates/corvid-runtime/src/ffi_bridge/approval_wait_exports.rs`) now starts the request's run through the one shared function, `request_run::start`, as `corvid serve` does:

- The runner is an `ApprovalDecider` opened for this process under the data directory. Its lock file tells another process whether this run is still alive.
- When told to wait, it sleeps `ASK_AGAIN_AFTER` and asks again. When it joins, it answers `202` as before. When it may run, it keeps the `StartedRun` in a static and returns 0, and the handler runs.
- The run ends in a hook registered with the C library's `atexit` (`end_run_at_exit`). Every end of a run reaches that hook, through `end_process` or the return from `main`. It runs after the request was answered and, if it reached `approve`, held. So the waiting request joins the approval and finds the request already held with this run's record, and keeps no record of its own.

## Decisions

- **End the run at process exit, not at the answer.** The process ends right after it answers, and the hold is written inside the answer. Releasing in the exit hook comes after both on every path: a value, an error, a refusal, a queued approval, and a stop. A process that is killed leaves its row naming a runner whose lock is free, and the next run of the same request takes it over (the shared rule).
- **One runner per request process,** as the shared module's doc and `ApprovalDecider`'s doc describe for a server that runs one process per request. Dropping the `StartedRun` drops the decider, which removes its lock file.

## Tested

- `the_same_request_sent_at_once_does_its_work_before_the_approval_once` now runs on both servers (`BUILT_SERVER_RESERVES_A_RUN = true`). Without the change, it failed on the built server on one run of two (`only the request that ran keeps a record`); the race does not fire every time. With it, it passed 4 runs of 4. The whole file passes (6 tests).
- The approval tests on built servers: `a_built_server_answers_approvals_for_a_program_that_holds_none`, `a_large_upload_is_held_on_disk_alike_on_both_servers`, `a_route_and_an_approval_refuse_alike`, `an_approval_holds_an_upload_by_its_checksum`, `an_approved_page_is_shown_as_a_page`, `each_approval_step_names_who_may_decide_it`, `several_approvals_in_one_request`, `the_requester_can_read_their_own_approval`, `two_servers_run_an_approved_request_once`, `serve_held_requests`.
- `corvid-runtime` lib (1027), `cargo check --workspace --all-targets`.

## Not tested

- Windows: no session here runs it. The exit hook uses the same `atexit` that the held-upload cleanup already relies on there.
- A process killed while it holds the reservation, on a built server. The takeover is held by the shared unit test `request_run::tests`, not by a built-server test.

## Found

`QueueApprover::join_waiting` is now called only by its own tests: both servers start the run through `request_run::start`. It is in a shared file, so Desktop decides whether to remove it.
