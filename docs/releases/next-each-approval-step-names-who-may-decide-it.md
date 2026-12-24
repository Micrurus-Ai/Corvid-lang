# Each approval step names who may decide it

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What is new

- **`reviewers: different` makes each step of a request a different person's decision.** In `@approval(...)`, `reviewers: different` means nobody approves two steps of one request. A reviewer who approved an earlier step and tries to approve a later one is answered `403 reviewer_decided_earlier_step`. They may still deny it. `reviewers: may_repeat` lets one person approve every step, which is what happened before. On `corvid serve`.
- **`approve FinanceSignOff(id) by "finance"` names the role that decides one step.** The step waits for that role's reviewers; a step without `by` waits for the policy's `role:`. The role must be declared and grant `approvals.decide`, or the program does not compile. On `corvid serve`.

## What breaks next

- **An entry point that can ask for more than one approval must say whether one person may approve every step** (warning `W0102`). Add `reviewers: different` or `reviewers: may_repeat` to its `@approval`. `corvid fmt` adds `reviewers: may_repeat`, which keeps what it does today, and `corvid upgrade check` lists the warning. It will stop compiling after the period in [what may change](../stability.md): two releases and six months.

## What did not change

- A program with one `approve`, or that declares no `reviewers:`, does what it did.
- A server built with `corvid build --target=server` refuses a program that uses `by` or `reviewers: different`, by name, until its half is built.
