# A request with several approvals is approved one step at a time

A request that reaches more than one `approve` now asks for each in turn:

```corvid
agent pay_out(id: Int) -> String:
    approve CheckAccount(id)
    approve SendMoney(id)
    return match Payout.insert(Payout(id, "paid")):
        Ok(saved) -> "paid " + saved.id.to_string()
        Err(_) -> "already paid"
```

The request waits at `CheckAccount(1)`. Approving it runs the request again from its start; it reaches `SendMoney(1)` and stops there, and `SendMoney(1)` waits on `/__approvals` as an approval of its own. The reviewer who approved the first step is answered `202`, with `detail` ("Approved `CheckAccount(1)`. The request now asks for `SendMoney(1)`, which waits for a reviewer.") and `next_approval`: its `id`, `action`, `arguments` and `poll` address. Their page says the same.

Approving `SendMoney(1)` runs the request to its end. `CheckAccount(1)` is not asked again: the server reads what was approved at each earlier step from the approval queue. Denying `SendMoney(1)` ends the request, and nothing after it runs.

The person who asked reads the address they were given. While a later step waits, the JSON there says where the whole request stands: `action`, `status`, `ran` and the result are the last step's, and `steps` lists each step's `id`, `action` and `status`. Their page says "Check account was approved. Send money is waiting for someone to approve it." A reviewer reading a step sees `follows` and `next_approval`, each with the step's `id`, `action` and `status`.

Each step takes the entry point's `@approval` policy and waits as long as it allows, counted from when that step was asked. The person who asked never decides any step. If the data changed and the request now reaches an earlier step with other values, it does not run: `409 approval_changed` names the step. An action's activity record follows the request to its next step.

What comes before an `approve` runs again on each approval's run, because each run starts from the beginning. Read and check before your approvals, and make your changes after the last one.

This works on `corvid serve` and on a server built with `corvid build --target=server`, which answer every step alike. Before, the second `approve` was refused with `409 approval_changed` and the request could only be denied.
