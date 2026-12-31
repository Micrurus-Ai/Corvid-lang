# An approval releases only its own role's work

An automated review of #1261 found that an approved step was matched by its name and values alone. It was merged without an answer.

A request that waits for a manager runs again when the manager approves. If the facts have changed, the program can reach `approve Release(id) by "finance"` where it had asked `approve Release(id)`. The name and the values are the same, so the manager's approval was taken for finance's, and the work was done.

## What changed

The approver a held request runs under is given the role that decided each step, which the queue has always stored, and the role an `approve` that names none is for. A step is answered yes only where its `approve` asks for the role that decided it. Otherwise nothing runs, the approval stays pending, and the reviewer is told: "`Release(2)` now needs the approval of `finance`, and it was put before `manager`, so nothing ran."

Both servers run a held request under that one approver, so both hold it. The same applies when a new build changes an entry point's `@approval(role: ...)` while a request waits.

## Tested

On Linux, on `corvid serve` and as a built server: a payment that becomes large while it waits for a manager is refused, and is not made, and one that stays small is approved as before. With the check switched off, the manager's approval makes the payment and the test fails. The older tests of who may decide each step, of several steps and of held requests pass. Not tested: Windows and macOS, and PostgreSQL.
