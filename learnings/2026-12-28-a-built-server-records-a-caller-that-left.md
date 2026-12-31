# A built server records a caller that left

When the caller of a plain action closes its connection before the answer, a server built with `corvid build --target=server` now stops the call and records it as `corvid serve` does:

```json
{"status": "cancelled", "reason": "the caller left before this call answered"}
```

It used to let the call run on until it ended or met the 30-second handler limit, and then recorded it `failed`. What the call did before it was stopped is kept, and nothing is undone. A call that must finish whether or not anyone waits is started as a run, with `Prefer: respond-async`.

A route that is not an action, and an action called by nobody signed in, have no record, and their work stops too when the caller leaves, on both servers.

The reference is [action runs](../docs/reference/action-runs.md#when-a-call-never-answers).
