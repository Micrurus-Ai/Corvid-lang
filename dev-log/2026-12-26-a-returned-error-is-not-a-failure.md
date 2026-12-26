# A returned error is recorded apart from a failure

Readiness item 611. Proposal: `docs/proposals/a-returned-error-is-not-a-failure.md`.

## What changed

- `corvid-runtime/src/activity.rs`: `Execution::Returned { at_ms, error }`, written `"status": "returned"`. `Execution::answered`, the one function both servers end a call that answered with, gives it for a declared error the action returned; it gave `Failed`. `Failed` now means only that the call did not answer.
- `corvid serve` (`serve_cmd/activity_log.rs`) decides a returned error with `reply::returned_an_error`, the test its reply's status is set by, in both places it decided it by hand (the record, and whether a reversible run offers undo). Those tested `Value::ResultErr` directly and so read an `Err` carrying a grounded mark as a success.
- A built server needed no change: its runner already calls `Execution::answered` (`ffi_bridge/action_endpoint_exports.rs`), and its held runs end through `approval_activity.rs`, which calls it too.
- The activity panel (`page_scripts/activity-history.js`) says "Not done: <case>" for `returned`. `scripts/verify_project_board.py` reads the new words where it read "Failed: Changed".
- `docs/reference/cli.md` and `docs/reference/action-runs.md` say what the record and a run's state say; a release note in `docs/releases/next-a-returned-error-is-not-a-failure.md`.

## Decisions

- **The word is `returned`.** It is what the program did, in the language's word, and is no other record status. `declined` is a confirmation's word and `refused` a check's. A person never reads it bare; the panel says "Not done".
- **No separate case-name field.** `error` carries the case as the reply does, as `failed` carried it.
- **Old records are not reinterpreted.** A guess from the shape of `error` would almost always be right, but not exactly; records are read as written, and the release note says so.
- **A run's own state stays `failed` in this slice.** It is decided by `corvid serve` and, separately, by the built server's run module in `corvid-driver/src/build/` (the native session's area), and a test holds the two equal. Changing it is the next slice, both halves together; the proposal lists every file, and `action-runs.md` says it is not built yet.

## Tested

- `corvid-runtime` `activity::tests::a_returned_error_is_recorded_apart_from_a_failure`: a returned error is `returned`, a failure to answer `failed`, a success unchanged; an old `failed` record reads back as `failed`; a `returned` record survives the store.
- `corvid-cli` `serve_activity`: the confirmed assistant request whose action returns `Changed` is `returned` (it held `failed`).
- `corvid-cli` `a_returned_error_is_recorded_apart_from_a_failure` (new): a success, a returned error and a fault (`10 / 0`), on `corvid serve` and a built server, give `succeeded`, `returned`, `failed`, and the two servers' records are equal.

See the pull request for what ran where.

## Found, not fixed here

- A run's `state` (`/runs/<run>`, `corvid act` on a durable action, the progress script) still says `failed` for a returned error: the next slice, above.
