# The same request sent at the same moment runs once

On `corvid serve`, two of the same request sent at the same moment to an entry point behind `@approval` now run once. The same request means the same route or action, the same input and the same person, in the same tenant.

```corvid
agent pay_out(id: Int) -> String:
    asked = Ledger.add("asked for " + id.to_string())
    approve CheckAccount(id)
    paid = Ledger.add("paid " + id.to_string())
    return "paid " + id.to_string()
```

If a person double-clicks the button that sends `POST /payouts`, the first request runs `pay_out` up to its `approve`. The second waits for the first to end, then joins the approval it reached. Both are answered `202` with the same approval, and the `asked for` row is written once.

Before this, both requests started before either was waiting, both wrote the row, and only at the `approve` did the second join the first.

How it works: the server reserves the request when its run starts, in the approval queue's store, by the same identity the join uses. A request that finds its own request running waits and asks again. The reservation ends when the request is answered, however it ends. One left behind by a server that stopped suddenly is taken over by the next run of the same request, so nothing stays blocked after a restart.

If the first request ends without reaching an `approve`, the second then runs, as a request sent a moment later would.

Not covered yet:

- A server built with `corvid build --target=server` still lets both run up to the `approve`. Its half is being built.
- Only requests that can wait for approval are reserved: a signed-in caller of an entry point behind `@approval`.
