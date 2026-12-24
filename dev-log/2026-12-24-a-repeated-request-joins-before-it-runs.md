# A request asked again while it waits joins before it runs: shared part and the serve half

Market-readiness item 349, found with #1250. Proposal: `docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`, section "A request asked again joins before it runs".

## What was wrong

The same request asked again while its approval waited ran its handler from the start, did its work before the `approve` (a table write, a model call, a charge), reached the `approve`, found the same request waiting, joined it and dropped its own record. The record was dropped, but the write had already happened twice.

## What changed

- `corvid_runtime::approval_queue::joining` holds the one join (`join_tx`): find the pending, unexpired approval for a request identity in a tenant, mark it asked again, audit it. `create_or_join` (the join at the `approve`) and the new `ApprovalQueueRuntime::join_waiting` (the join before a run) both call it.
- `QueueApprover::join_waiting` asks the queue for the request the approver is for, and returns the `ApprovalQueued` the run would have stopped with, or `ApprovalFailed` if the queue could not be read.
- `corvid serve`: `run_route::joined_before_it_runs` builds the same queue approver the run would use (one `queue_approver` function for both) and asks it before the handler runs, for routes and for actions. When it joins, the outcome is that `ApprovalQueued`, and everything after (the activity record, dropping the record, the `202`, the run header) goes the way a run that stopped at its `approve` goes. The handler never runs.

## Decisions

- **The identity at the start is the identity at the approval, exactly.** `request_identity` is the route or action, the person and the input. It holds neither the approval's label nor the `approve` statement's arguments. The queue joins on that text and the tenant, and moves it to each next step. Serve already computed it before the run. So no case needs a label it cannot know before running, and the check needs no narrowing to entry points with one possible first approval.
- **Joining without running is safe.** It decides nothing. The waiting approval runs from its own record, with fresh reads, when approved. A second request that, run, would have taken another path (its own first write already there) loses only an answer that came from a write the person never meant.
- The join at the `approve` stays, for two of the same request that both started before either waited.

## Found and filed

- Two of the same request sent at the same moment, before either is held, both pass the check and both run their work before the `approve`. Closing it needs the request reserved when it starts, not only when it is held. In the PR body as a new finding.

## Tested

- `a_request_asked_again_while_it_waits_does_nothing_before_it_joins` (in `an_approval_does_what_comes_before_it_once.rs`) failed before the fix: 2 rows after asking again, 1 expected. It passes after: one row before the first step, asking again between the steps joins the second step and writes nothing, three rows at the end.
- `a_request_joins_the_same_request_that_waits_before_it_runs` (runtime unit test): same request joins; a different input, person or tenant does not; an approver with no request joins nothing.
- See the PR for the full list run and what did not run.

## Not built

The built server's half (Mac): its runner computes the same identity before the handler runs and should call `QueueApprover::join_waiting` there. The test's `BUILT_SERVER_JOINS_BEFORE_IT_RUNS` turns the built case on, together with `BUILT_SERVER_HALF` from item 247.
