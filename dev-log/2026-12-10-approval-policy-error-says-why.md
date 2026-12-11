### An approval policy that cannot work is one error that says why

**Why.** Market readiness item 74, found by the second dry run. A route's `@approval` named the role `manager`, which was not declared. `corvid check` printed "invalid approval policy on route `/refund`" twice. The reasons were only in the label under the underline, where a long line pushes them off the screen, and both carried the same help: "add a complete `@approval(...)`", which the route already had.

**What was weak, and what changed.**
- *The reason was after a colon.* The report's first line is the message up to its first colon. The message was "invalid approval policy on route `/refund`: reason", so the first line never held the reason. Each message is now one sentence that names the declaration and has no colon before the reason: "the approval policy on route `/refund` names the reviewer role `manager`, and role `manager` is not declared in the identity block".
- *One cause, two errors.* A role that is not declared also means no declared role may decide, and both were reported. Whether any role may decide is now asked only once the named role exists.
- *One help for four different problems.* Each reason carries its own: for a role that is not declared or cannot decide, the line to write under `roles:`; for a policy with nothing to approve, remove it or add the `approve`; for a missing policy, the full `@approval(...)`.

**Decision.** The help is part of the error value, set where the reason is found. A help chosen later from the message's text would drift from it.

**Proof.** `approval_policy_error_says_why`: a role not declared is one error with the exact sentence, no colon before the reason, and help naming the line; writing that line makes the program compile. A role that cannot decide, a missing policy and a policy with no `approve` each give one error with their own help. The checker's existing tests of these cases pass unchanged.

**Not tested here.** The tests were not run against the old messages. How the report looks in a terminal was checked by eye in the dry run, not by a test.
