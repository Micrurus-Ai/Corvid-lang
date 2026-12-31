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

How often a call says so is the store's (`AnsweredCalls::still_running_every`), so both servers read it from one place. `corvid serve` calls the store off its own workers (`spawn_blocking`), since the store may wait for another writer.

A new test switch, `CORVID_TEST_STILL_RUNNING_EVERY_MS`, makes the saying happen every so many milliseconds. It was added at Desktop's request, so a test can see both servers say it. Like every switch, only a run made for tests honours it, and any other run refuses to start with it set. It is listed with the others in the book's testing chapter, the CLI reference and "what works today".

A heartbeat was chosen over tying the key to the server start that runs the call, as the activity history does: tied to the start, a call whose caller left would hold its key until the server stopped, which is worse than ten minutes. What a stopped call's retry should get is 796, which needs a proposal and the owner's yes.

The stopped-call behaviour is read from `corvid_runtime::answered_calls` (`UNFINISHED_AFTER_MS`, `arrive`), not reproduced over ten minutes.

## Tested

On macOS:
- New store tests: `a_call_that_still_runs_keeps_its_key_however_long_it_runs` holds a call through thirty minutes of saying it runs, through a retry and a sweep, then frees it after ten silent minutes. `a_store_made_before_calls_said_they_run_is_read` covers an old store.
- The store's tests (20) pass.
- These keyed-call test files pass on both servers: `a_retried_call_is_answered_once_on_both_servers`, `serve_retried_calls`, `a_built_server_can_be_told_to_keep_nothing`, `a_store_that_fails_is_not_described_to_the_caller`, `a_run_receipt_is_given_alike_on_both_servers`, and the keyed late-call test.
- New `a_keyed_call_says_it_still_runs_until_it_ends_or_its_caller_leaves`, on both servers. With the switch at 200 ms it reads `seen_ms` from the store: it moves while a three-second call runs, and stops once a caller leaves part way. It failed with the built runner's thread turned off ("Built: ... None then None"). It also failed with `corvid serve`'s drop guard kept from running, because the call went on saying it ran after its caller left.
- The switch's own tests (13) and `a_test_switch_is_honoured_only_in_a_run_made_for_tests` (11) pass, as do the time-limit tests (15) and the runtime's library tests (1318).
- `cargo check --workspace --all-targets` and the launch check pass.

## Not tested

- Linux and Windows, which CI runs.
