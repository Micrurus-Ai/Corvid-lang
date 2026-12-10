### A reviewer is shown what they are asked to approve

**Why.** Found while starting the approver's page (market readiness item 66). `approve CloseAsRefunded(id, reason)` put a request in the queue with the name `CloseAsRefunded` and nothing else. The arguments were passed to the approver and dropped there. A manager deciding ten refunds saw the same word ten times, with no ticket, no customer and no amount. An approval given without seeing what it covers is not a control.

**What changed.**
- The queue keeps the arguments of the `approve` statement with the request, in one transaction with it (`ApprovalQueueRuntime::create_with_arguments`, a new `approval_arguments` table that an existing store gains when it is opened).
- `GET /__approvals` and `GET /__approvals/<id>` answer with `arguments`, in the order written, and the list also carries `expires_ms`.
- Arguments that cannot be read fail the listing with an error. A reviewer is never shown a request with them silently left out.
- They are read for the reviewer's own tenant only.

**Decisions.**
- *A table beside the queue, not a column in it.* The queue's rows are read by position in several statements and built in nineteen places. A table of its own adds the data without touching any of them, and `create` stays as it was for callers with no arguments.
- *A request stored before this has no arguments,* and is shown with none. That is the one case, and it ends as old requests are decided or expire.
- Three tiers: the backend's `approve` statement is the one place the arguments are written; the approver's page (next slice) and an assistant asking what is waiting both read them from the same answer.

**Still weak, to be filed.**
- *An approval is not bound to its arguments.* Approving re-runs the held request with the `approve` answered yes. If the data changed in between, the re-run can reach the `approve` with other arguments than the reviewer was shown. The re-run should compare, and refuse and ask again when they differ.
- *`corvid approvals inspect` and `queue` do not show the arguments.*
- *The proposal for the approver's page assumed the approve and deny endpoints take the CSRF token from a form field.* They read only the header; the page slice adds the field.

**Proof.**
- `an_approvals_arguments_are_kept_with_it` (queue): kept in order, none for a request without them, nothing for another tenant or an unknown id.
- `serve_approval_arguments` (a real `corvid serve`): two requests for different tickets are listed with their own arguments, one fetched by id shows them, and approving the first runs that request.
- The existing approval tests of the server, the command line and the runtime pass.

**Not tested here.** The new server test was not run against the old code; it reads a field that did not exist. A store written by an earlier version and opened by this one is covered only by the table being created when missing, not by a test with an old file. The full workspace suite was not run locally.
