# A request joins only once the first is held

Follow-up to #1314 (readiness item 371), found running its test under heavy load.

## What was wrong

`ApprovalQueueRuntime::start_run` joined a waiting approval before it looked at who runs the request. The first of two requests sent at once queues its approval during its run, but its request is held (with the record of what it did before the `approve`) only after the run returns. A second request that started in that gap joined at once, was answered first, and, finding nothing held yet, was held in the first one's place with an empty record. The first then found the request held and dropped its own record. Approving would then have done the work before the `approve` again. The test saw it once in six runs as `records() == 0` where 1 was expected.

The same gap was there before #1314 (from #1267), for the join before a run.

## What changed

`start_run` now checks the reservation first: while a living run holds the request, the answer is "wait", even when the approval that run reached already waits. The first run removes its row only after it is answered and its request held, so the second joins a held request. When the join finds a row left by a runner that is gone, it removes it in the same transaction.

## Tested

- `request_run::tests::the_same_request_sent_at_once_waits_and_joins_the_first` now also asserts that the second waits after the first has queued its approval and before it is answered, and that waiting is not counted as asking again. Seen failing before the change, passing after. See the PR for the full run.

## Not tested

- The race on a real server is timing-dependent; the end-to-end test `the_same_request_sent_at_once_does_its_work_before_the_approval_once` passes, but a pass does not prove the gap closed. The unit test above holds the ordering exactly.
- The built server's half stays open (Mac).
