### A request asked twice waits once

**Why.** A tester found that the same request, asked again while the first waited for approval, was held a second time, and a reviewer who approved both ran it twice: two refunds (readiness item 186). The owner chose, on 2026-12-17, that the second request joins the first (proposal "Approvals a developer can try and test", section 4, option A).

**What changed.** When a request reaches its approval, the approval queue looks for the same request still waiting: the same route or action, the same person, and the same input as sent, compared in each argument's lossless encoding, in the same tenant and not expired. If one waits, nothing new is queued: the person is answered that approval's id, the approval is marked asked again, with an audit event, and the request held for it stays as it was. Found and made in one transaction, so two at once still make one. Once the first is approved, denied or expired, asking again is a new request.

The queue keeps each request's identity in a table of its own, `approval_requests`, beside the queue. A queue written by an earlier release reads as before: its approvals have no identity to join.

The reviewer sees it: the approvals page says "asked again once; it runs once", and the JSON listing carries `asked_again`.

**Why the input, not what the approval shows.** An approval can show the same values for two different requests (`approve WipeColumn(column)` for two requests with different notes). Joining by what it shows would drop the second request's input in silence. The test holds that such two stay two.

**This changes what a correct program does**, as the owner approved: a second identical request is no longer its own request. It has its own heading in the 0.2.5 notes.

**Tested.** A new served test: asked twice, one waits and the second answer is the first's id, listed as asked again once; a different input, and the same input from another person, are their own requests; two requests the approval shows alike but whose input differs stay two; after a denial, asking again is new; the request approved then runs once with its input. It failed before the change (two ids). The approval and action test files (39 tests), the runtime's approval tests (56) and the approvals page's unit tests (6) pass. On Linux.

**Not tested.** Two identical requests at the same instant from two servers sharing a data directory: the transaction holds within one process's connection; across processes SQLite's write lock serializes them, which was not exercised.

**Both tiers.** A built server cannot hold a request for approval yet; it refuses such a route by name. The rule lives in the runtime's approval queue, which a built server will use when it can, with this test run against both then.
