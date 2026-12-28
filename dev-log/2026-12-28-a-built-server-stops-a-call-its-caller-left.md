# A built server stops a call its caller left

2026-12-28. Readiness 722. Runs on both servers, held by one test that runs both.

## What was wrong

Since 426, a built server stopped a plain call's runner when its caller left, but only for a call the runner had recorded, which is a signed-in person's action. A route that is not an action, and an action called by nobody signed in, have no record. They ran on until they ended or met the 30-second handler limit, asking the model and writing for nobody. `corvid serve` drops the work of every plain call whose caller left, at its next step.

## What changed

The wait on a plain call's runner stops the runner when the caller left, whether or not the call was recorded. A recorded call's record is still ended as the caller's leaving, and logged, as since 426. A call with no record has nothing to end or log, as on `corvid serve`.

## Decisions

- **The same rule for every plain call.** The rule is about the connection, not the record. A run started with `Prefer: respond-async`, and a stream, take their own paths and are unchanged.
- **What it did is kept.** A table write a route made before its caller left is kept, as on `corvid serve`. A transaction the runner had open is rolled back by the database when the process ends, as it is when `corvid serve` drops the work mid-transaction.

## Tested

On macOS, one run each:

- New `the_work_of_a_caller_that_left_stops_on_both_servers`. A route and a signed-out caller's action each ask the model twice, one question after the other. On each server, the caller leaves while the first question is being answered, then the model answers, and the questions are counted.
- **Before and after.** Before the change: `[("Serve GET /ponder", 1), ("Serve POST /actions/muse", 1), ("Built GET /ponder", 2), ("Built POST /actions/muse", 2)]`. With it, 1 for each.
- `a_request_that_never_answered_is_recorded_as_stopped`: 3 passed, the recorded call's caller leaving among them.
- The 75 test files that run a built server, with the new test: 76 files, 198 tests passed, none failed, on macOS.

## Not tested

- Windows.
- A route that streams, or an action that answers with a run receipt, whose caller leaves. Those take their own, unchanged paths.
- `scripts/both_engines.py` and the full workspace.
