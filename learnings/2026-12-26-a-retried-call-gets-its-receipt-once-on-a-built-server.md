# A retried call gets its receipt once on a built server

On a server made by `corvid build --target=server`, a call that asks for a run receipt (`Prefer: respond-async`) and carries an `Idempotency-Key` now gets its receipt once, as under `corvid serve`. A retry with the same key and input is given the same receipt, naming the same run, with `Idempotent-Replayed: true`. No second run starts. Before, the built server refused such a call with `501 run_receipts_not_built`.

A key on an action that answers a stream is still refused with `400`, on both servers, because a stream is sent as it is made and is never kept.

Every run receipt `corvid serve` gives, a built server now gives too. One thing is still not built: cancelling a run whose call's body was streamed. That cancel is refused with `501`.
