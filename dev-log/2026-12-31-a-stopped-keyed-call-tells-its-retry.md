# A keyed call that stopped part way tells its retry so

Slices 1, 2 and 3 of [the proposal](../docs/proposals/a-stopped-keyed-call-tells-its-retry.md), readiness 796, approved by the owner in writing on 2026-12-31 (relayed by Desktop).

## What it is

A call sent with an `Idempotency-Key` that stopped before it answered (its server stopped or crashed, or its caller left) left its key held as still running for ten minutes of silence. After that the key was free, and a retry ran the action again, though the first call may already have done part of its work. Now the store `corvid_runtime::answered_calls`, which both servers call, judges a call silent for three of its sayings (three minutes) stopped part way. It keeps an answer of its own for it, `409 call_stopped_part_way`, which names the first call's run when that is known. That answer is kept for the declared time, so nothing runs a second time under the key. When the caller leaves, the server that stops the call keeps that answer at once, on both servers:
- `corvid serve` keeps it from a guard dropped with the call's work;
- a built server keeps it where it stops the runner, through the same short runner run that keeps an answer (`hand_to_keep`, now the one place both use).

## Decisions

- **The judgement is made in the arrival's own transaction.** Of retries that arrive at once, one writes the answer and each is given it.
- **A late real answer replaces only a kept stopping.** A call judged silent on a machine that slept may still answer, and a later retry then learns what it did. `answer` replaces a row whose `stopped` is 1; a call's own answer is never replaced, and `stopped` writes only where no answer is.
- **The kept time of a stopping counts from when it was judged.** A call can be judged silent long after it arrived, and its answer would otherwise expire at once.
- **The silent wait is three sayings**, and it shrinks with the test switch for the saying.
- **Another input to a stopped key is refused** (`422 idempotency_key_reused`): running again takes a new key.
- **The run is named at arrival.** Each server knows the call's run when it admits it, and names it only when the program records its requests, as its answers name a run in `Corvid-Run`. So a crash's answer can name the run, and one write is enough.
- **What a caller sees** is what the owner was told: the answer and its words, at once when the server knows (slice 2), after about three minutes when it could not. Letting a keyed call finish after its caller leaves is not part of this.

## Found

- Readiness 967, a call whose answer could not be kept: its key no longer goes to a second run. After three minutes of silence a retry is told the call stopped part way. The first caller is still answered as if the answer were kept, so 967 stays open, and Desktop, who filed it, is told.

## Tested

On macOS:
- the store's tests (25), including the new ones:
  - a silent call is judged stopped and its run named;
  - a stopped call with no run named is told without one;
  - a call stopped when its caller left is told at once;
  - an answer after the judgement replaces only it;
  - the silent wait is three sayings;
  - retries arriving at once on separate connections are all told it stopped;
  - an old store is read;
- `a_keyed_call_says_it_still_runs_until_it_ends_or_its_caller_leaves`, on both servers, extended. A caller leaves part way. The store holds the `409` before any retry arrives, so the server kept it, not the silent wait. The retry is told `call_stopped_part_way` in the proposal's words, and both servers name a run alike. With `corvid serve`'s guard disabled, it failed for serve; with the built server's keeping disabled, it failed for the built server;
- `a_keyed_call_whose_server_crashed_tells_its_retry_it_stopped_part_way`, on both servers: a keyed call is heard running, its server is killed and started again on what it kept, and the retry is told `retry_in_progress` until the call has been silent for three sayings, then `call_stopped_part_way`, kept for later retries. With the silent wait made endless, as it was in effect before, it failed: the retry was told `retry_in_progress` to the end;
- the servers' tests that send keyed calls, listed in the pull request.

The new tests are written against the new API, so they could not run before the change. Before it, a retry after three minutes was told `retry_in_progress`, and after ten minutes it ran the action (`Arrival::First`), which these tests refuse.

## Found in review

The pull request's review found that the sweep could still let a stopped call run twice. It deleted a call that had not answered once it was silent for three minutes and older than the declared time, before any retry judged it. With one minute declared, a call last heard from at minute one was forgotten by the sweep a built server runs before each arrival, and a retry at minute four ran the action again. The sweep now judges such a call stopped part way, as a retry would, and keeps that answer for the declared time from then, in one transaction. It forgets only answers past their time. `a_sweep_keeps_that_a_silent_call_stopped` failed before the change (the sweep forgot the call) and passes after, and `a_sweep_leaves_a_call_still_running` now holds that the silent call is judged, not forgotten.

## Not tested

- Windows and Linux, until the pull request's run.
