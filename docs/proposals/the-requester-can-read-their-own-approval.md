# The requester can read their own approval

**Status:** decided 2026-12-14 and built in the same change. Market readiness item 125.

## The problem

A request that needs approval is answered `202` with an address to poll:

```json
{"approval_id": "…", "status": "pending", "poll": "/__approvals/…",
 "detail": "this write is approval-gated; a pending approval has been queued. Poll the `poll` URL for the decision."}
```

The person who made the request then gets `403 insufficient authority` at that address, before and after the decision. Reading an approval needs `approvals.decide`, the reviewer's permission. So the reply tells the requester to do something they are not allowed to do, and an application has no way to show "your refund is waiting" or "your refund was approved". The second AI tester (2026-12-13) hit this in its first approval.

## The design

`GET /__approvals/<id>` answers two kinds of caller.

**A reviewer** (holds `approvals.decide`, same tenant): everything, as today.

**The requester** (the signed-in person who made the request, same tenant): the state of their own request and nothing else:

```json
{"id": "…", "action": "CloseAsRefunded", "status": "pending",
 "created_ms": 1765670000000, "updated_ms": 1765670000000}
```

`status` becomes `approved`, `denied` or `expired` when it is decided.

Anyone else signed in gets `403 insufficient authority`, as today. Signed out is `401`, as today. The list, `GET /__approvals`, stays the reviewer's.

Who the requester is comes from the approval's own record, written from the verified session when the request was made. Nothing the caller sends is used to decide it.

## What the requester's view leaves out, and why

- **The arguments.** They are the values the program passed to `approve`, which the program computed. They can hold what the requester never sent and should not see (an internal account, a risk score).
- **The last handler error.** It is the reviewer's tool for deciding whether to retry.
- **The tenant and the requester's id.** The caller is the requester; it tells them nothing.

Nothing is exposed that the source did not already give this person: they made the request and were handed its id.

## Alternatives considered

- **A separate address for the requester** (`/__approvals/<id>/status`). The `202` already names one address to poll. A second would be a second way to say the same thing, and the first would still not work.
- **Give requesters the full record.** Shorter code, and it leaks the computed arguments.
- **Answer anyone else `404`** so an id cannot be confirmed to exist. Ids are random and unguessable, and today's `403` is what clients and the audit log already see for this case. Kept.
- **Change the `202` to not mention polling.** It hides the gap instead of closing it.

## Using all three tiers

- **Backend:** the record already knows who asked. The check is one comparison against the verified session.
- **Frontend:** a page can now poll the address its own `202` named and show the person the state of what they asked for.
- **AI:** nothing new. An assistant acting for a person asks through that person's grant; reading approval state through a grant is not part of this change.

## Non-scope, filed

- **The result of an approved request reaching the requester.** Today the reviewer's approve call runs the held request and the reviewer gets its result; the requester sees only `approved`. Stronger: the result is kept and the requester can read it, or is told. Filed on the readiness list.
- **A page for the requester.** This change is the JSON a page needs.
- **Native builds.** The approval endpoints are served by `corvid serve`.
