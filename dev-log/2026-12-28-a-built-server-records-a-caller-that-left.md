# A built server records a caller that left

2026-12-28. Readiness 426, the built server's half. `corvid serve`'s half was #1481. Runs on both servers, held by one test that runs both.

## What was wrong

When the caller of a plain action closed its connection, `corvid serve` dropped the call's work at its next step and recorded it `cancelled`, "the caller left before this call answered". A built server let the runner go on until it ended or met the 30-second handler limit, and recorded `failed`, "the handler did not finish within its 30000 ms timeout". The same program recorded the same event two ways, and the built server did work for nobody.

## What changed

- **The request watches its caller.** A plain call's wait in the built server holds a `CallerWatch`. Like `corvid serve`, the server is told a caller left by its request being dropped: when the connection closes before the answer, the watch is dropped unanswered and says so.
- **The wait stops the runner and ends the record.** The loop that waits on the runner reads the watch. When the caller has left and the runner has recorded the call (it named its activity entry), the loop:
  - stops the runner;
  - ends the entry through a runner started with `CORVID_ACTIVITY_END` and `CORVID_ACTIVITY_END_CALLER_LEFT`, which now means "a plain call's caller left" when no stream items are given;
  - logs `corvid server: POST /actions/ponder: stopped, because the caller left before this call answered`, `corvid serve`'s line with the built server's prefix.
- **The record is ended only while it is pending** (`end_if_pending`), so a run that ended its own record first, or a server past its drain deadline that already recorded the stop, is kept. The ending runner prints `ACTIVITY_ENDED_LINE` when it ended the entry, and the line is logged only then, as `corvid serve` logs only then.
- The words (`CALLER_LEFT_UNANSWERED`) and the names the two sides share are the runtime's constants, filled into the generated server.

## Decisions

- **Only a recorded call is stopped.** 426 is about the record. A route that is not an action, and an action called by nobody signed in, have no record. Stopping their runners would change what those programs do on a built server, so that is filed as 722, with the test that would hold it, and not folded in here.
- **The parent ends the record, not the runner.** The runner's cancel line (`run_receipts::CANCEL_LINE`) stops it at its next call, but the runner records that stop as its person's. The proposal named two ways out, and this is the one with no new message between the two processes: the parent stops the runner, then ends the record.
- **Stopped at once, not at the next step.** `corvid serve` drops the call's future, which stops it at its next await. A built server stops the process within the wait loop's 5 ms. What the call did before is kept on both, and nothing is undone.

## Tested

On macOS, one run each:

- `a_caller_that_leaves_a_plain_action_is_recorded_as_having_left` now runs on `corvid serve` and on a built server, and both read `cancelled` with the caller-left reason.
- **Before and after.** With the template and runtime change stashed and the CLI rebuilt, the same test failed on the built server: `left: [{"error": {"public": "the handler did not finish within its 30000 ms timeout"}, "status": "failed"}]`. With the change, it passes.
- The other tests in that file (the killed server on both servers, two servers on one directory): passed.
- The wider set, run together, 10 files and 47 tests, all passed: `a_built_server_compiles_without_warnings` 1, `a_request_that_never_answered_is_recorded_as_stopped` 3, `a_run_receipt_is_given_alike_on_both_servers` 1, `a_runs_progress_is_followed_alike_on_both_servers` 1, `a_stopped_server_finishes_its_requests` 2, `every_ended_run_is_charged_to_its_activity` 2, `native_routes` 29, `serve_activity` 5, `serve_activity_undo` 2, `serve_activity_undo_rows` 1.

## Not tested

- Windows.
- A caller that leaves an action that answered with a run receipt, or one whose stream had opened. Both take other paths, unchanged here, and are held by their own tests.
- `scripts/both_engines.py` and the full workspace.

## Found on the way

- 722: a call with no record runs on in a built server when its caller leaves (above).
