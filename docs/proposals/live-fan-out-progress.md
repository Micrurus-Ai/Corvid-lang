# Live progress for an action that fans out

**Frontend proposal, 2026-11-30.** A person summarizing 40 documents sees intermediate progress while work is running. An assistant with the same authorized access can read those counts. The action retains its declared result and input order. No new Corvid syntax is needed.

## Subscribe to an invocation

Advertise progress support in the action contract. A caller opting in sends `Prefer: respond-async` on the ordinary authenticated action POST. Preserve input validation, CSRF, permissions, confirmations and approvals. An approval receipt keeps its existing meaning. Once execution is admitted, allocate the run handle before dispatch and return HTTP 202 with this distinct receipt:

```json
{"kind":"action_run","run":"r1","progress":"/runs/r1/progress"}
```

Return the status URL in `Location`. Both URLs are same-origin. GET the progress URL with `Accept: text/event-stream`; GET the status URL for the current state and eventual declared result or public failure. Returning only the final response's `Corvid-Run` header would make it impossible to subscribe in time. Existing synchronous and streaming callers keep their current protocols.

Authorize both reads against the actor, tenant and applicable delegation. Possession of an ID grants nothing. Recheck on reconnect and terminate delivery on expiry or revocation, even while idle. Use private, non-cacheable responses. Publish the compiler's group label and counts only; keep document names, payloads, costs and full traces off this stream. A durable job uses its persisted handle and existing retention policy; a transient run lost on restart may become unavailable. Reopening a page reads the same handle. Never retry the POST automatically, including when the first receipt was lost.

## Event shape

Each SSE event replaces the caller's progress snapshot for one run. Its decimal event ID increases within that run. For example:

```text
id: 17
event: progress
data: {"run":"r1","state":"running","groups":[{"id":"g1","parent":null,"label":"parallel for doc","total":40,"running":6,"completed":9,"errored":1,"cancelled":2,"closed":false}]}

```

Show **12 of 40 finished**, with nine successful, one errored and two cancelled. Pending equals total minus running and all terminal counts. A zero-item group closes at zero. Give each group instance its own ID; for nested groups use a parent reference such as `{"group":"g1","index":3}`. Never sum nested groups into the parent's item count.

Capture the snapshot and register the subscription atomically. Send the current snapshot immediately on first connection and reconnect, including when the cursor is behind retained history. A client replaces its state and ignores duplicate or older IDs. Slow clients can skip intermediate snapshots. On action termination send a final snapshot with run state `succeeded`, `failed` or `cancelled`, then close. The client stops reconnecting and reads the status URL. Closing one group does not end the run; disconnecting alone does not mean cancellation.

## Producer and acceptance

Attach the observer to the shared [group lifecycle](../../crates/corvid-runtime/src/parallel_group.rs). Use the [canonical event definitions](../../crates/corvid-runtime/src/parallel_events.rs) for schedule, branch start, branch finish and final outcomes. Assign the group ID at schedule and identify branches by their original index. Emit live observations when work happens: the trace buffers flush in input order at join, too late for live progress. At join reconcile every terminal index exactly once, including cancellations before start. Preserve input-ordered trace replay. Use bounded, coalesced delivery outside execution locks; the browser must not block inference.

The dev console's separate lineage view uses the canonical group and branch kind names and distinguishes cancellation from error. Branch spans have zero direct cost; model calls carry the spend. Show engine/device only if present. A streamed timeline ends at the terminal run_completed record.

Backend owns the observer, receipt and authorized reads. Frontend owns the subscription and accessible progress view. Verify intermediate progress before join in the interpreter and native execution, out-of-order finishes, nested/repeated groups, zero inputs, cancellation before start, reconnect across missed updates, revocation while idle, and exactly one execution after reconnect. Check durable-job recovery after closing the page. Streaming partial results and exposing raw traces remain outside this proposal.

The enhanced action form can recognize an admitted run by its JSON receipt. Use the browser's EventSource to reconnect to that receipt with its last event ID. The form keeps the submit button pending until tracking ends and displays the authorized status response after the terminal snapshot. Enable the POST preference when the application contract supplies its per-action capability. Inferring support from the action's name or result type would change the submission path for unrelated actions.
