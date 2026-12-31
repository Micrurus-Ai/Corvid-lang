# A runner the built server stops leaves its late answer for a retry

Reported by Desktop from a failed run of the cli tests (52863567829), in `an_action_past_its_limit_is_told_to_every_caller_and_recorded_as_failed`. On the built server, the first keyed call was answered `504` after 3 s, and the log said the server had stopped a runner that did not stop itself. A retry with the same `Idempotency-Key` 400 ms later was told `409 retry_in_progress`, where it should have got the kept `504`.

## Cause

The runner claims the key and names it to the server (`KEEP_LINE`). The server keeps the answer under it once the run has answered. When the server itself stops a runner past its limit, it returned `HandlerError::TimedOut(run)`, which dropped the named call. Nothing kept the `504` its caller got. The key stayed held as running until it counted as unfinished, ten minutes later, and every retry until then was told to wait for a call that was already dead.

## What changed

`HandlerError::TimedOut` now carries the call it named, `{ run, keep }`. The request keeps the late answer under it as for any other answer, so a retry gets the same `504` marked `idempotent-replayed: true`, as when the runner stops itself and as `corvid serve` does.

## The other ways a run ends

I checked each case Desktop listed against `corvid serve`:
- **A crash, or being killed from outside:** the runner's exit is read as an `Ok` output that still names the call, so its `500` is kept already.
- **A stream:** a keyed call to an action that answers a stream is refused before it runs, on both servers.
- **The caller left:** nobody is answered. `corvid serve` drops the call's work and keeps nothing, so the key is held until the call counts as unfinished. The built server does the same. Holding the key is the safe side: the first call may have done its work, and a retry inside those ten minutes is told it is still running instead of running it again.

## Tested

On macOS:
- New test `a_runner_the_built_server_stops_leaves_its_late_answer_for_a_retry`. It freezes the call's runner with `SIGSTOP`, so the runner cannot stop itself and the server must, every time. Before the fix the retry got `409 retry_in_progress`; after it, the kept `504`, replayed.
- The time-limit test file (15 tests), the retried-call tests (3), the driver's library tests (381) and `cargo check --workspace --all-targets` pass.

## Not tested

- Windows, where the new test does not run, since freezing a process needs `SIGSTOP`. The change itself is not platform-specific.
- Linux, which CI runs.
