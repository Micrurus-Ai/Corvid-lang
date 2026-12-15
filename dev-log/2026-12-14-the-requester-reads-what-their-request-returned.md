### The requester reads what their request returned

**Why.** Market readiness item 134. A request that needs approval is answered `202` with an address to poll. A reviewer approves, the held request runs, and the reviewer is answered with its result, because their call ran it. The person who asked read `approved` and never what came back.

**What this change does.**
- The answer the reviewer is sent is kept under the approval's id, in a new store beside the held requests: in memory with no data directory, on disk with one. New file, `serve_cmd/approved_results.rs`.
- The requester's read of their own approval carries `result` (and `result_kind` for a page). A reviewer's read carries it too.
- The requester is shown it only while they may still make the request: the entry point's rule is checked again against their roles as they are now. Otherwise they read `approved` without it.
- It is kept as long after the decision as the request was allowed to wait for one, the approval policy's own `expires`. After that the read gives `result_kept_until_ms`, and the answer is dropped from the store the first time anyone asks.
- An answer over one mebibyte is not kept; the read gives `result_too_large: true`.

**Decisions.** In the proposal: kept apart from the approval queue (an audit record is not application data); no retention setting of its own (the policy's `expires` is the author's statement); not for ever and not read-once.

**Using all three tiers.** The result is encoded once by the route's reply type. A page waiting on an approval can show the outcome. An assistant whose action was held reads the same address and gets a typed result where it got a word.

**Found while doing this.** A change of a person's roles ends their sessions from before it, so someone who has lost a permission is first refused outright and must sign in again. The re-check of the entry point's rule is what holds after they do. The test covers both.

**Tested.** A new serve test: nothing to read while pending; the requester reads exactly what the reviewer was sent; another person with the same permission is refused; the result outlives a restart; a reviewer coming back finds it; a requester who lost the permission and signed in again reads `approved` without it. The store's unit tests, in memory and on disk: read back, gone after its time and not brought back by an earlier clock, too large, reopened. The earlier requester test, the held-request tests and the approval tests pass.

**Not tested.** The time limit and the size limit through a running server (the store's unit tests hold them). A request that answers a page, read by its requester.
