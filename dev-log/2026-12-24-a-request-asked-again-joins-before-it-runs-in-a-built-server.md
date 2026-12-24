# A request asked again joins before it runs, in a built server

This is the built server's half of readiness item 349. `corvid serve`'s half and the shared part shipped in #1267.

## What changed

- **`corvid_route_join_waiting`**, a new runtime export. Compiled code calls it in a route's or action's entry after every argument is held (`corvid_route_hold_argument`) and after an action's call is recorded, before the handler runs. It is emitted only for an entry that can wait for approval.
  - It builds the queue's approver with the same identity the `approve` would use, and calls `QueueApprover::join_waiting`.
  - When the same request waits, it answers `202` through the existing `answer` path. That path finds the request already held, so it holds nothing new and keeps no upload. An action's entry is marked as waiting for that approval.
  - A queue that cannot be read stops the run with the runner's failure answer.
- **One builder.** `approver(label)` and the join share `queue_approver(label)`, so the identity and the policy are built in one place.
- **A held request's own run** (an approval's run) never joins.

## Test

`an_approval_does_what_comes_before_it_once::a_request_asked_again_while_it_waits_does_nothing_before_it_joins` now runs on both servers; the `BUILT_SERVER_JOINS_BEFORE_IT_RUNS` switch is removed. With the call left out of compiled code, the built server wrote the row before the `approve` a second time (2 rows, 1 expected), and the test failed. With it, the test passes.
