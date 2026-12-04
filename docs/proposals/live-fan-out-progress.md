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

Capture the snapshot and register the subscription atomically. Send the current snapshot immediately on first connection and reconnect, including when the cursor is behind retained history. A client replaces its state and ignores duplicate or older IDs. Slow clients can skip intermediate snapshots. On action termination send a final snapshot with run state `succeeded`, `failed` or `cancelled`, then close. Serve reports cancellation in branch counts. The client stops reconnecting and reads the status URL. Closing one group does not end the run; disconnecting alone does not mean cancellation.

## Producer and acceptance

Attach the observer to the shared [group lifecycle](../../crates/corvid-runtime/src/parallel_group.rs). Use the [canonical event definitions](../../crates/corvid-runtime/src/parallel_events.rs) for schedule, branch start, branch finish and final outcomes. Assign the group ID at schedule and identify branches by their original index. Emit live observations when work happens: the trace buffers flush in input order at join, too late for live progress. At join reconcile every terminal index exactly once, including cancellations before start. Preserve input-ordered trace replay. Use bounded, coalesced delivery outside execution locks; the browser must not block inference.

The dev console's separate lineage view uses the canonical group and branch kind names and distinguishes cancellation from error. Branch spans have zero direct cost; model calls carry the spend. Show engine/device only if present. A streamed timeline ends at the terminal run_completed record.

Backend owns the observer, receipt and authorized reads. Frontend owns the subscription and accessible progress view. Verify intermediate progress before join in the interpreter and native execution, out-of-order finishes, nested/repeated groups, zero inputs, cancellation before start, reconnect across missed updates, revocation while idle, and exactly one execution after reconnect. Check durable-job recovery after closing the page. Streaming partial results and exposing raw traces remain outside this proposal.

The enhanced action form can recognize an admitted run by its JSON receipt. Use the browser's EventSource to reconnect to that receipt with its last event ID. The form keeps the submit button pending until tracking ends and displays the authorized status response after the terminal snapshot. Enable the POST preference when the application contract supplies its per-action capability. Inferring support from the action's name or result type would change the submission path for unrelated actions.

## Opt in from a browser form

A page opts its enhanced form region into progress with `data-corvid-form-progress`. The form sends the contract's preference on its ordinary action POST when that capability exists. An explicit region keeps existing receipt fields, page refreshes and live-page actions on their established submission paths unless the author asks for progress. The server supplies the counts and result for both the form and an independently authorized assistant. A terminal status read displays the action's own HTTP status and JSON body. When EventSource closes on an HTTP error, a status GET distinguishes lost access from a missing run without resubmitting the action.

A region with a stable HTML `id` can also declare `data-corvid-form-resume`. On admission the form puts its region, action name and opaque run ID in the page URL fragment. Opening that URL again reads the contract's status and stream endpoints. The authorized status must name the same action before its result is shown. This keeps handles out of server request URLs for the page and allows several tabs to follow different invocations. Browser storage keyed only by page or action would let one tab overwrite another tab's run. The ordinary progress opt-in keeps the page URL intact.

## Backend, as built (2026-12-03)

FP-1 to FP-4 are on `main`; FP-5 (native fan-out) remains.

- **Durable runs (FP-4, 2026-12-03):** [Durable batch runs](durable-action-runs.md) keep the form subscribed while queued or waiting. A durable run reports the same `groups` an in-memory run does. They are kept with the run, in its `progress_groups`, so a page that reopens or reads after a restart sees them, and each change raises the run's revision, the stream's event id. A durable run that runs again replays from its journal, so its live groups restart from pending. Each group keeps the furthest it reached, so a reader never sees its counts fall.

- **Contract:** every action that requires a sign-in carries `"progress": {"prefer": "respond-async", "status": "/runs/{run}", "stream": "/runs/{run}/progress", "cancel": "/runs/{run}/cancel"}`. An action that runs without a sign-in has no one to bind a run to, so `Prefer: respond-async` on one answers `400` `respond_async_needs_sign_in`.
- **Receipt:** `POST /actions/<name>` with `Prefer: respond-async` runs every check as before, then answers `202` with `{"kind":"action_run","run":"r…","progress":"/runs/r…/progress"}`, `Location: /runs/r…` and `Cache-Control: private, no-store`. A run ID is a random URL-safe token after `r`.
- **Status:** `GET /runs/<run>` answers `{"run","state","groups":[…],"action"}`, and once the run has ended also `"result": {"status": <the reply's HTTP status>, "body": <the reply's JSON>}`.
- **Stream:** `GET /runs/<run>/progress` sends `event: progress` with a decimal `id:` and the snapshot as `data:`. The current snapshot comes first. The last one carries `succeeded`, `failed` or `cancelled`, and the stream then closes.
- **Authorization:** each read checks the action's own `requires` afresh, through the session or an assistant grant that covers the action, and must come from the person and tenant who started the run. Anyone else gets `404`. A stream rechecks before each event and every second while idle. When access is lost it ends without a final snapshot, and the reads then answer `401` (a revoked role ends its session) or `403`.
- **Retention:** a transient run lives in memory, so a restart loses it. A finished run stays readable for 15 minutes.
- **Cancellation:** The authorized [cancel endpoint](cancel-a-run.md) can end a run with a 499 result. A sibling cancelled by a branch failure still counts toward the failed run's group totals.
- **Not yet:**
  - `corvid serve` runs actions on the interpreter. Native code reports through the same group lifecycle, proven by a runtime test, but serve does not yet run native code.
