# Every ended run is charged to its activity: a guard test

A report from the built server's half (#1263) said `corvid serve` leaves `cost_usd` off the
entry of a stream that fails (`fail_after_two` in
`an_actions_stream_is_sent_alike_on_both_servers`).

## What was found

It does not reproduce on `main` (9fbcdf783). Replaying that test's exact serve sequence three
times gave `fail_after_two` `cost_usd: 0.0` every time, as for the streams that complete and the
one whose caller left. Under `corvid serve` a run ends one of two ways, and each is charged once:

- a run that does not answer a stream (an answer, a declared error, a failure, an `approve`
  that queued, a person's cancel, a durable job's wait) is charged in `actions::run_with`
  right after the run returns, before any of those branches;
- a run that answers a stream is charged in the stream's one end (`route_stream::Ending`, a
  `FnOnce` taken once), whether it completes, fails or its caller leaves.

`corvid serve` has no handler timeout: `CORVID_HANDLER_TIMEOUT_MS` is a built server's.

## What changed

`every_ended_run_is_charged_to_its_activity` holds each ending with no model call ($0) and with
one ($0.0042): a stream that fails after two items, a stream that completes, a run that fails
without streaming, and one that answers. Nothing else changed.

## Tested

- The new test passes on `main`, without any change to the code. It was not seen failing, because
  the bug does not reproduce here.
- `serve_activity`, `serve_action_runs`, `an_assistants_action_shows_its_cost_and_reason`.

## Not tested

- The built-server comparison test itself: it was not run here.
- An `approve` that queues, and a person's cancel, are charged by the same line as the cases
  tested, but have no case of their own in the new test.
