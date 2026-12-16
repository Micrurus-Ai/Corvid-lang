### An approved request runs once across servers on one data directory

**Why.** Two `corvid serve` processes sharing a data directory could both run an approved request: each kept its own note of what it was deciding. The second was answered `500` with `handler_outcome: succeeded` after doing the work again (issue #666, market readiness item 148). The store for this was built in the slice before; this slice makes the server use it.

**What this change does.**
- `serve_cmd/begun_decision.rs`: the approve and deny endpoints begin a decision in the approval queue's store before anything runs, record through it, and give it back when the request did not run to a decision.
- A second decision while one is in progress, at any server on the directory, is `409 decision_in_progress`, as it was within one server.
- A decision begun by a server that is gone is `409 decision_interrupted` to an approval, and a denial closes it; the audit record names the decider and says the request may have run.
- The two refusals are worded once, in the runtime beside the reviewer's other refusals, for a built server to use.
- The queue's own rules (expiry, delegation) are checked before the decision is begun, so an expired approval is marked expired as before.

**Found and strengthened.** A request that ran and whose decision then could not be written was left pending, and the next approval ran it again. It now stays begun, reads as interrupted, and only a denial closes it.

**Tested.** Three new tests each start two real servers on one directory: the second's approve and deny are refused while the first runs the request, which is then approved once; a run that fails on one server is given back and approved on the other; a server killed while deciding leaves the approval refused to approval and closed by a denial. With them, 30 tests of approvals over HTTP pass (actions, the approver's page, arguments, the requester's view, refusals). On Linux.

**Not tested.** The new tests against the old code: the fault was found and shown by the macOS session on main, and the first new test asserts the answer the old code could not give (`decision_in_progress` from a second server). Windows and macOS, which CI runs. A browser. The case where giving a decision back fails, which needs a store that refuses a write.

**Open.** The approvals page and the reviewer's view do not show a decision in progress or interrupted yet (third slice). A data directory shared between computers is not protected; the approve chapter says so.
