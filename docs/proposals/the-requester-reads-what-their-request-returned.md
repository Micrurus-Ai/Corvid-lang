# The requester reads what their request returned

**Status:** decided 2026-12-14. Slice 1 is built; slice 2 is on the readiness list with item 134. Market readiness item 134, filed when the requester was let read their own approval ([proposal](the-requester-can-read-their-own-approval.md)).

## The problem

A request that needs approval is answered `202` with an address to poll. A reviewer approves it, the held request runs, and its result is sent to the reviewer, because the reviewer's call is the one that ran it. The person who asked polls and reads `approved`. What their request returned, they never see:

```text
POST /refunds                      -> 202 {"approval_id": "ap_1", "poll": "/__approvals/ap_1"}
GET  /__approvals/ap_1  (requester) -> 200 {"id": "ap_1", "action": "IssueRefund", "status": "pending"}
POST /__approvals/ap_1/approve (reviewer) -> 200 {"status": "approved", "result": {"refund": 42}}
GET  /__approvals/ap_1  (requester) -> 200 {"id": "ap_1", "action": "IssueRefund", "status": "approved"}
```

The requester asked for a refund and cannot learn its number. A page that waits on an approval can say "approved" and nothing more.

## The design

The answer the reviewer was sent is kept with the approval, and the requester's read of their own approval carries it:

```text
GET /__approvals/ap_1 (requester) -> 200 {"id": "ap_1", "action": "IssueRefund", "status": "approved",
                                          "result": {"refund": 42}}
```

1. **What is kept** is the request's answer exactly as it was encoded for the reviewer: `result`, and `result_kind: "page"` when the request answers a page. It is the value the requester would have been sent had no approval been needed, in the same encoding, so nothing reaches them that the route does not already send its caller. A `Secret` cannot be in it: it cannot be encoded.
2. **Where.** Beside the held request, in the same store: in memory for an app with no data directory, on disk beside the approval queue for one that has it. A result survives a restart exactly when a held request does.
3. **Who reads it.** The requester, by the rule already built: the approval's record names who asked, written from the verified session; nothing the caller sends decides it. And the request's own rule is checked again at the moment of reading: if the route requires a permission the requester no longer holds, the result is not shown and the read answers `approved` without it. Being let ask is not being let read the answer for ever.
4. **A reviewer** reading the approval sees the result too. They were sent it when they approved.
5. **How long.** As long after the approval as the request was allowed to wait for one: the approval policy's own `expires`, counted again from the decision. The author already declared that time for this action; no second number is asked for and none is assumed. After it, the read answers `approved` and `"result": "expired"` is not invented: the field is absent and `result_kept_until_ms` says when it went.
6. **How much.** A result over one mebibyte is not kept. The read then says `result_too_large: true`. A request that answers that much is not one to hold for an approval and poll for.
7. **A failed run** keeps nothing: the approval stays pending, as today, and the requester reads `pending`.
8. **`not_needed`** (the request ran without reaching the approved call) keeps its result the same way: the request ran and the requester is owed its answer.

## Alternatives considered

- **Tell the requester to ask again.** The request already ran once; a refund asked for twice is the fault approvals exist to prevent.
- **Push the result to the requester** (a stream, a webhook). A page can already poll the address it was given; pushing is a second channel with its own failure modes, and can be added over this store later.
- **Keep it in the approval queue's record.** The queue is the audit record of who asked and who decided; a response body is application data with its own retention. Kept apart, it can be dropped without touching the audit trail.
- **Keep it for ever, or until read once.** For ever is a retention policy nobody chose. Read-once loses the result to a dropped connection.
- **A retention setting of its own.** One more number to declare for every approval. The policy's `expires` is already the author's statement of how long this request matters.

## Using all three tiers

- **Backend knows** the route's reply type, so the kept result is encoded once by the rule every response uses.
- **Frontend gets for free:** a page that waits on an approval can show the outcome, not only that there was one. The approvals page shows a reviewer the result when they return to a decided request.
- **AI:** an assistant whose action was held reads the same address and gets the typed result, where it now gets a word.

## Slices

1. The store, the requester's and reviewer's read, the checks above, and tests: a requester reads the result; another person does not; a requester who lost the route's permission does not; a result past its time and one too large are named.
2. The page a person is sent to after a held form (`/__approvals/<id>` in a browser) shows the result.

## Non-scope

- Pushing the result to the requester.
- Results of runs that failed.
- A native server: approvals in a built server are the native-callers work.
