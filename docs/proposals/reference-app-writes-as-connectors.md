# The reference apps' writes go through connectors

**Problem.** Each reference app declares five dangerous write tools (`issue_support_refund`, `merge_pull_request`, `execute_payment_intent`, …) and ships no implementation. A request gets approved, then fails with an unknown-tool error, so no reference app runs an approval end to end. Found 2026-12-01 by the runbook audits.

## The tempting fix, and why not

A `tools.py` beside each app could return a receipt for each tool. The approval flow would then run out of the box. But a deployed copy of the app would answer "refund issued" while issuing nothing, and nothing in the source or the contract would say so. That is a hidden default on the most consequential path the app has: the laws forbid it, and it is worse than the failure it replaces.

## The design: a write is a connector operation, and its mode is declared

Corvid already has the construct for "the same call, mocked or real": a connector. Its `modes:` are declared in source, and `corvid serve` refuses to start an app with connectors until the operator names a mode. Each reference app's writes become operations of one connector to the provider they write to:

```corvid
connector helpdesk:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://helpdesk.example.com/api"
    modes: [mock, real]

    operation issue_support_refund(req: SupportRefundRequest) -> SupportRefundReceipt dangerous uses refund_write:
        POST "/refunds" body req
        auth: bearer(helpdesk_token)
        mock: SupportRefundReceipt(req.ticket_id, "mock-refund", req.amount_usd)
```

- **`corvid serve --mode mock`** runs the whole approval flow end to end: request, `202` and a queued approval, then the reviewer approves (now possible, with `corvid auth grant`), the operation runs and a receipt comes back. The mode is the operator's stated choice. The trace and the contract show it, and every mock receipt says `mock-…` in its id.
- **`corvid serve --mode real`** calls the provider with the declared credential, a `Secret`, read from the environment. The mode cannot be omitted, and nothing falls back to mock.
- **`dangerous` and `uses`** stay on the operation, so the approval gate, the effect checks, the cost bound and the contract are unchanged. The `approve` in each route still has to come before the call.

## Alternatives considered

- **`tools.py` mocks:** rejected above, a silent fake on the write path.
- **Leave the tools unimplemented and document `--with-tools-cdylib`:** honest, but no reference app ever shows its approvals working. That is exactly what they exist to show.
- **A `mock:` clause on `tool` declarations:** a second way to say what a connector already says. It breaks the one-obvious-way rule.

## Across the tiers

- **Backend:** one declaration per write. Its route, effects, approval and mock answer all live on it.
- **UI:** the approval inbox and the activity log show the operation and its receipt, mocked or real, from the same record.
- **AI:** an assistant offered the action sees the same operation and the same approval. Mock mode makes an assistant demo safe to run, and visibly so.

## Slices

- **RW-1:** customer support. Five operations on a `helpdesk` connector. `serve --mode mock` approves and runs a refund end to end in a test.
- **RW-2 to RW-5:** code maintenance (git host), finance operations (payments), personal executive (mail and calendar) and personal knowledge, one slice each.
- **RW-6:** the runbooks' boot steps use `--mode mock`, with the real-mode credentials listed per app. The deploy commands already require `--connector-mode` for a program with connectors.

## Non-scope

- **Real provider integrations,** beyond the declared base URL and auth. The real mode is correct and refused until configured, but these are reference apps, not production clients.
- **The held request surviving a restart.** That is filed separately.
