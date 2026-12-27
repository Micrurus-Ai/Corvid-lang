# A streamed action's run gets a receipt on a built server

A server made by `corvid build --target=server` now gives a run receipt (`Prefer: respond-async`) for an action that answers `Stream<T>`, as `corvid serve` does. Before, it refused with `501 run_receipts_not_built`.

The run ends with its stream. `GET /runs/<run>` gives `succeeded` when the stream completes and `failed` when it fails. Its result keeps the items sent, how many there were, and how the stream ended:

```json
{"status": 200, "body": {"items": [1, 2], "items_sent": 2, "ended": "completed"}}
```

`POST /runs/<run>/cancel` stops a streamed run at its next model or tool call. The run ends `cancelled` with status 499, and the person's record says they stopped it, with the items already sent.

A built program's stream now stops when its run is cancelled, as on the interpreter. Before, the model and tool calls inside a stream were made even after the person cancelled.

Still not built on a built server: a receipt for a call with an `Idempotency-Key`.
