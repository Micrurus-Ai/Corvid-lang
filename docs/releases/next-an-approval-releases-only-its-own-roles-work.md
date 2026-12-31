# An approval releases only its own role's work

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**An approval by one role no longer stands for another's.** A program can ask a manager for a small payment and finance for a large one, with the same `approve` name and values. If a payment became large while it waited for the manager, the manager's approval released it. Now nothing runs, and the reviewer is told whose approval it needs.

**Who is affected:** programs that name a role with `approve ... by "..."` in one branch and not in another, for the same call, and programs whose `@approval` role changed in a new build while requests waited.

**What to do:** nothing in the source. If your program has such a branch, look through the approvals decided so far for ones another role should have decided.
