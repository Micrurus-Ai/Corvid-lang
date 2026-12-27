# A built server follows a run's progress

Slice 2 of [run receipts on a built server](../docs/proposals/run-receipts-on-a-built-server.md). A built server now gives a run's fan-out counts in its status read, and its progress stream at `GET /runs/<run>/progress`, as `corvid serve` gives them. Before, the status read always said `"groups": []` and the stream was refused `501 run_receipts_not_built`.

## How it runs

- **The runner reports.** When the route runner admits a run, it gives it a `RunProgress`, the type `corvid serve` gives its runs, so the program's fan-out reports to it exactly as the interpreter's does (`ffi_bridge/run_progress_exports.rs`). Each snapshot newer than the last one written goes to the server as one `corvid-progress:` line on standard error. The last one is written again from an `atexit` hook, so the server holds every change before the run settles: the server joins the runner's standard error before it reads the answer.
- **The bridge's binding builds on itself.** A request bound its runtime once, for a held record. A receipt run's progress is bound later, at admission, and one request can be both. So the binding is now a slot each binding builds on (`BridgeState::bind`), not a once-only cell.
- **The server keeps and serves.** The generated server keeps each run's latest snapshot in a watch channel. When the run ends, it keeps the result and then sends the final snapshot with the end state, as `corvid serve` does, so a follower told the run ended reads its result at once. The stream sends the current snapshot, one per change, and the final one, then closes. Before every delivery, and once a second while nothing changes, a runner in its check mode checks the reader again, so a revoked session ends the stream.
- **One copy of each word.** The progress line, the event's type and the once-a-second re-check are in `corvid_runtime::run_receipts`. `corvid serve` now takes the event type and the interval from there too; what it answers does not change.

## Measured

What one check of a run's reader costs on a built server, as the proposal asks: on an Apple M3, 2026-12-25, five rounds of 40 reads of one run (each read is one check), the server built by `corvid build --target=server` in release with the runtime library from this checkout's dev build. Median about 9.2 ms a read, every round between 9.1 and 9.3 ms; a read of a run that does not exist, which needs no check, about 0.15 ms. So an idle open stream costs about 1% of a core. That is high for a page with many open streams, so the stronger form is filed as readiness item 332: one long-lived check runner per server, the same check, measured again with a release runtime library.

## Found and fixed on the way

The runner's writer first waited with `block_on`. The bridge's own test (`every_native_wait_goes_through_wait`) refused it, because a direct `block_on` on a parallel arm holds up every other arm. It now waits through `ffi_bridge::wait`.

## Tested

- `a_runs_progress_is_followed_alike_on_both_servers` runs one program on both servers: a two-branch `parallel` whose first prompt waits until the test releases it. Compared alike: the snapshot with one of two finished, a status read while it waits, the final snapshot and the stream closing after it, the event IDs only increasing, the status read at the end, a reconnect reading the outcome at once and closing, and another person told `404`. It fails without this change, where the built server refused the stream with `501`. It passed four runs in four.
- `a_run_receipt_is_given_alike_on_both_servers` now holds only cancel as refused by name.
- `serve_action_runs` (11), `native_routes` (29), `an_approval_does_what_comes_before_it_once` (2), `a_large_upload_is_held_on_disk_alike_on_both_servers` (6), and `run_receipts::tests::a_progress_line_is_the_snapshot_with_its_id`.
- `cargo test -p corvid-runtime --lib` (1050) and `-p corvid-driver --lib` (307).

## Not tested

- A revoked session ending an open stream on a built server. The code re-checks as `corvid serve` does, but no test revokes a session mid-stream on both servers yet.
- A nested fan-out on a built server. Native code reports nested groups to the same `RunProgress`, held by the runtime's own tests, but this test has one group.
- The measurement with a release runtime library.
