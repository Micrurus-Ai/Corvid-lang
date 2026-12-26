# A retried call gets its receipt once on a built server

The last piece of [run receipts on a built server](../docs/proposals/run-receipts-on-a-built-server.md), readiness 431, now closed.

## What changed

- `corvid serve` keeps a keyed call's `202` receipt as that call's answer, so a retry with the same key and input is given the same receipt and starts no second run. A built server refused such a call with `501 run_receipts_not_built`.
- The route runner now admits the key, and refuses a key on an action that answers a stream, before it says the run is admitted. A retry is answered from the store there and never admits a run.
- The admission line now carries the call to keep, named on the line before it. The server keeps the receipt through `keep_answer`, the store `corvid serve` keeps, and the retry is answered with `Idempotent-Replayed: true`.
- The runner's `not_built` helper had nothing left to refuse, so it is gone.

## Decisions

- The receipt is the kept answer, not the run's final result, because that is what `corvid serve` keeps: a retry is told where the run is, and reads its result there.

## Found and filed

- **370.** The one `run_receipts_not_built` left on a built server is the cancel of a run whose call's body was streamed. Its runner reads that input to its end, so it has nowhere to hear the cancel. Filed with what stronger looks like.

## Tested

- `a_run_receipt_is_given_alike_on_both_servers` now compares, on both servers: a keyed receipt, its retry giving the same run, the retry's `Idempotent-Replayed` header, and a key on a streamed action. It failed before with the 501.
- `a_retried_call_is_answered_once_on_both_servers`, `serve_retried_calls`, `a_run_is_cancelled_alike_on_both_servers`, `a_runs_progress_is_followed_alike_on_both_servers`, and the runtime lib (1122).

## Not tested

- A retry while the first keyed call's runner has not yet admitted its run. The receipt is kept as the run is admitted, and the store refuses a retry while its first call is unfinished (409), as under `corvid serve`. No test races the two.
- Windows and Linux.
