# A built server gives run receipts

A call to an action with `Prefer: respond-async` now gets the same `202` receipt from a built server as from `corvid serve`:

```text
POST /actions/move_card          Prefer: respond-async
202 {"kind":"action_run","progress":"/runs/r…/progress","run":"r…"}
Location: /runs/r…

GET /runs/r…
200 {"action":"move_card","groups":[],"result":{"body":"moved 3 to Done","status":200},"run":"r…","state":"succeeded"}
```

- Only the person who started the run reads it. Anyone else gets `404 unknown_run`, and a caller with no sign-in gets the action's own `401`.
- An action that lets anyone in gives no receipt: `400 respond_async_needs_sign_in`.
- The status read ends `failed` when the action returned its declared error, with that error's status and body.

Not yet on a built server, each refused with `501 run_receipts_not_built`:

- the progress stream, `/runs/<run>/progress`;
- cancelling a run, `/runs/<run>/cancel`;
- a receipt for an action that answers a stream;
- a receipt for a call with an `Idempotency-Key`.

Fan-out counts are not in the status read yet either: `groups` stays empty. All of these are planned in `docs/proposals/run-receipts-on-a-built-server.md`.
