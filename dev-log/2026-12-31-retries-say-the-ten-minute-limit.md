# A running call keeps its key, and the reference says what a retry gets

At Desktop's request, from readiness 796. "Retrying a call safely" in `docs/reference/action-runs.md` said only that a retry while the first call still runs gets `409 retry_in_progress`. Only a proposal said the key is held for ten minutes.

It now says:
- what a retry gets after a call stopped without an answer: `409` for ten minutes from when the call arrived, then the action runs again, with nothing saying the first call may have done part of its work;
- that a call the server stopped at its time limit keeps its `504`;
- one limit, with what is planned: a stopped call can run twice.

## A call that still runs keeps its key

Desktop read a second case from the code, and it is fixed here before it is documented. The ten minutes counted from when the call arrived, whether or not it still ran. So an action running longer, under a request time limit over ten minutes, had its key taken, and a retry started the action again beside it. `corvid serve`'s clearing of answers past the declared time also cleared a call that still ran.

Now:
- A first call says it still runs every minute (`AnsweredCalls::still_running`, `STILL_RUNNING_EVERY`). The built server's runner does it from a thread; `corvid serve` does it from a task that ends when the call ends, also when the call is dropped because its caller left.
- Its key is free only once nothing has said so for ten minutes (a new `seen_ms` column; a store made before it reads its calls as last heard from when they arrived).
- The sweep keeps a call heard from within the ten minutes.

A heartbeat was chosen over tying the key to the server start that runs the call, as the activity history does: tied to the start, a call whose caller left would hold its key until the server stopped, which is worse than ten minutes. What a stopped call's retry should get is 796, which needs a proposal and the owner's yes.

The stopped-call behaviour is read from `corvid_runtime::answered_calls` (`UNFINISHED_AFTER_MS`, `arrive`), not reproduced over ten minutes.

## Tested

On macOS:
- New store tests: `a_call_that_still_runs_keeps_its_key_however_long_it_runs` holds a call through thirty minutes of saying it runs, through a retry and a sweep, then frees it after ten silent minutes. `a_store_made_before_calls_said_they_run_is_read` covers an old store.
- The store's tests (20) pass.
- These keyed-call test files pass on both servers: `a_retried_call_is_answered_once_on_both_servers`, `serve_retried_calls`, `a_built_server_can_be_told_to_keep_nothing`, `a_store_that_fails_is_not_described_to_the_caller`, `a_run_receipt_is_given_alike_on_both_servers`, and the keyed late-call test.
- `cargo check --workspace --all-targets` and the launch check pass.

## Not tested

- No test runs a call for over a minute on either server, so neither server's saying is seen in a test. The store's rule is tested with given times; the two callers are short loops, read but not run past their first minute.
- Linux and Windows, which CI runs.
