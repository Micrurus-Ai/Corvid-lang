# A request asked again while it waits joins before it runs

On `corvid serve`, when the same request is sent again while its approval waits, the server now joins the waiting approval before it runs anything. The same request means the same route or action, the same input and the same person, in the same tenant.

```corvid
@approval(role: "manager", risk: "payout", data: "account", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
route POST "/payouts" body Ask -> json String requires authenticated:
    return pay_out(body.id)
```

If `pay_out` adds a ledger row before its `approve`, and the person presses the button twice, the second press is answered `202` with the first press's approval. The row is written once. The approvals list shows the request was asked again.

Before this, the second press ran `pay_out` from its start, wrote a second row, and only joined the approval when it reached the `approve`.

The check happens before the handler runs, so the second press gets the waiting approval's `202` even when a fresh run would have taken another path. Joining decides nothing: the waiting approval still runs from its own record when someone approves it.

Not covered yet:

- Two of the same request sent at the same moment, before either is waiting, both run. The second joins at the `approve`, as before.
- A server built with `corvid build --target=server` still runs the second request up to the `approve` before it joins. Its half is being built.
