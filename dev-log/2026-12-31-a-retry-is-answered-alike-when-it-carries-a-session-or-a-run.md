# A retry is answered alike when it carries a session or names a run

## What it is

Two places where a review said a built server answers a retried action call differently from `corvid serve`. Both are now held by tests, and neither needed a change: the built server already answers both as `corvid serve` does.

- **A keyed call to an action that lets anyone in, sent with a session.** `corvid serve` keeps answers by person, and reads the person only on an action that requires a sign-in. The review read the built server's runner as passing any caller it found. In fact the runner gives an open action no policy, so it never reads a caller, and both servers answer `400 retries_need_sign_in`. The retried-call test now sends that call on both servers.
- **The run a replay names.** The review read `corvid serve` as keeping the first call's `Corvid-Run` header with its answer, and asked which run a replay names. Both servers name the retry's own run, in one `Corvid-Run` header, distinct from the first call's. A new test holds that on both servers.

## Decisions

- **Guard tests, not code.** Each finding was checked with a test before any change; each test passed on both servers as written. A change would have been a second spelling of a rule both servers already keep.

## Tested

On macOS: `a_retried_call_is_answered_once_on_both_servers` (2 tests) and `a_replay_names_its_run_alike_on_both_servers`, each running `corvid serve` and a built server.

## Not tested

- Linux and Windows, until the pull request's own run.
- A replay's run in the trace files themselves; the test reads the header only.
