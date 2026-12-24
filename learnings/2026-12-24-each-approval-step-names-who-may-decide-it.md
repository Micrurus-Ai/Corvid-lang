# Each approval step names who may decide it

A request that reaches more than one `approve` waits for each in turn. Two things are now said in the source.

**Who may approve the steps.** `@approval(..., reviewers: different)` means nobody approves two steps of one request. A reviewer who approved the first step and tries the second is answered `403 reviewer_decided_earlier_step`; they may still deny it. `reviewers: may_repeat` lets one person approve every step.

**Which role decides a step.** `approve FinanceSignOff(id) by "finance"` sends that step to the finance reviewers. A step without `by` goes to the policy's `role:`.

```corvid-fragment
agent pay_supplier(id: Int) -> String:
    approve ManagerSignOff(id)
    approve FinanceSignOff(id) by "finance"
    return "paid"
```

A route or action that can reach more than one `approve` and declares no `reviewers:` is warned (`W0102`). It still compiles, as `may_repeat`, until the stability period ends; `corvid fmt` writes `reviewers: may_repeat` in. Two in a row count, and so does one in a loop or in an agent it calls.

Both run on `corvid serve`. A built server refuses them by name until its half is built.
