# A decided request says whether it ran

Readiness item 925.

## What was wrong

"denied" closes three endings: a reviewer said no; a server stopped while deciding, so the request may have run; and, in a store an older release wrote, a request that ran without needing its approval. The `409` a second decision gets told all three as "This request was already denied." A person who reads that sends the request again.

## Decisions

- **The refusal asks what the request's own address already asks,** `whether_it_ran`, which reads the reason the closing was recorded with. Nothing new is stored, and rows written before read rightly.
- **`ran` is a new field, and `status` is as it was,** so a caller that reads the status is not changed.
- **When the trail cannot be read, it is `unknown`,** never `no`.
- **An approved step whose request waits for another** says that the request has not run. It was told as the whole request.

## Tested

On Linux (WSL): the runtime's approval tests (93), among them the sentence and the word for each ending; and on `corvid serve` and a built server, the tests of a request that did not need its approval, of two servers sharing one store, of what a reviewer is shown and of how a route and an approval refuse (11).

## Not tested

A server really stopped in the middle of deciding, and then asked again: its ending is put in the store by a unit test. The store of an older release, in the same way.
