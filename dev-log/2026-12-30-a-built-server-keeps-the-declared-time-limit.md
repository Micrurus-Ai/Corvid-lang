# A built server keeps the declared time limit

The built server's half of the declared request time limit (docs/proposals/a-request-time-limit-is-declared.md, slice 2). `corvid serve`'s half is built in parallel by the other session; one test file holds both servers.

## What was built

- **The generated server reads each route's and action's limit from the program** (`ROUTE_LIMITS`, beside `ROUTES`), with the sentence from `corvid_runtime::request_limit`. A request past a declared limit is answered `504` with `request_timeout` and the sentence. A request that belongs to no one route (a sign-in, the activity feed, a person's approval) runs under the longest limit the program declares, so it is never cut shorter than a route.
- **The runner stops itself.** A runner stopped from outside leaves its run's trace without an end and its call's record pending. So the native route runner keeps its own clock (`ffi_bridge::request_deadline`). At the limit it ends the run's trace failed with the sentence, ends an action's call as failed with it, and answers through the declared-stop path (`TypedStop::RequestLate`), which already answered a stream, a JSON caller and a browser alike. A block `atomic:` still open never commits.
- **One decision.** The answer and the stop are decided once, under one lock: a run that answers first is never stopped, and a run stopped first never answers. A commit that has begun ends whole before any stop. A stream's clock starts again with each item. A run given a receipt is answered at its `202`, and its run goes on.
- **The server as the last guard.** It stops a runner that outlives its limit by a second, says so in its log, and answers the same body.
- **`CORVID_HANDLER_TIMEOUT_MS`** is read only for a server that declares no limit, and is named with a warning at start and by `corvid doctor`, from a new `RETIRING` list in `corvid_runtime::retired_settings`, which both read.

## Decisions

- **Inside the runner, not only outside.** Killing the runner from the server was the existing mechanism and the simplest. It cannot write the run's end or roll a commit back cleanly, and the proposal requires the run to be recorded as failed with the sentence. A runner-side clock reuses the declared-stop path every other limit already takes.
- **The longest limit for a request that belongs to no route.** The alternative, the server's own `timeout:`, would cut an approval that resumes a route with a longer limit of its own.
- **A commit that has begun finishes, and the stop comes right after it**, so that request is answered `504` with those writes kept: what was done stays done. Agreed with the other session, so both servers behave alike.

## Found and fixed on the way

- The shared test's program did not compile (a stream route without `json`, a prompt inside `atomic:`, `.rows()` on a list). Told the other session, which repaired it.
- `gh pr create --label full-ci` can race its label, so a pull request ran the short check while reading green (found by the interop session). Fixed in its own pull request; what remains is readiness 770.

## Tested

- `a_request_past_its_time_limit_is_ended_on_both_servers`: all 11 tests pass on the built server, with the expectations corrected as told to the other session. The `corvid serve` side is that session's half and was not run here.
- `build_server` (6), `corvid-runtime` lib (1288), `request_limit` (4), and the retiring-setting test.

## Not tested

- On Windows and Linux: only macOS here. The test that a loop stops using the processor checks it on Linux alone.

## The fold with `corvid serve`'s half

- **A caller slow to read does not make a stream late.** The runner's clock pauses from when an item is written until the caller has taken it (`request_deadline::item_or_wait`, which now does the write). The server's own per-item watchdog clears its clock while it waits for the caller. Before, a caller who stopped reading for longer than the limit had its stream ended at item 2,711 of 60,000. That is held by Desktop's `a_caller_slow_to_read_does_not_make_the_request_late`, which now runs on both servers.
- **One rule for a route's limit.** `RequestLimit::for_route` takes the server's `timeout` line and the route's, so `corvid serve` (which holds the lowered program) and the built server's runner table (which holds the parsed one) both call it. A unit test holds the five cases.
- **A stopped runner leaves no open transaction.** A runner is a process of its own for each request, and the stop ends it. Its connections close with it, and Postgres rolls back what a closed connection left open.

The shared test, 12 cases, passes on both servers.
