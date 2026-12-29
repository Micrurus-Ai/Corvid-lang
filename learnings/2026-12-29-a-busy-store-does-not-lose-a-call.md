# A busy store does not refuse a write that could wait

Writes Corvid makes to its own stores at the same moment (the activity history, the approval queue, held requests, durable jobs) now wait their turn. Four of them used to fail some of those writes with "database is locked" when another request was writing, most often on a built server, where every request has its own connection.

A call with an `Idempotency-Key` that finds the store of kept answers busy for more than five seconds is answered `503 store_busy`: the call was not run, and the same call with the same key can be sent again. It used to be `500 store_failed` with "database is locked". See [Retrying a call safely](../docs/reference/action-runs.md#retrying-a-call-safely).
