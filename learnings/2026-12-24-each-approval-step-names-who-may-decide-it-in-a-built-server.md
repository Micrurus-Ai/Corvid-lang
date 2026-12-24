# Each approval step names who may decide it, in a built server

A server built with `corvid build --target=server` now holds both approval-step rules, as `corvid serve` does:

- `@approval(..., reviewers: different)`: nobody approves two steps of one request. A second approval by the same reviewer is answered `403 reviewer_decided_earlier_step`. A denial stays open to every reviewer.
- `approve FinanceSignOff(id) by "finance"`: that step waits for the reviewers of the role it names.

A built server used to refuse to build a program that used either rule; now it builds and runs it. The same program gives the same answers on both servers, held by `crates/corvid-cli/tests/each_approval_step_names_who_may_decide_it.rs`.
