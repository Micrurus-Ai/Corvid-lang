# Every refused action call says why

On `corvid serve`, every refusal of an action call given after the caller is let in now ends the call's run with a `request.refused` event, not only a refused input:

- a body in a media type no action reads (415);
- a plain call to an action that runs as a durable job (409, `respond_async_required`);
- each refusal of a call that carries an `Idempotency-Key`: retries not declared, a key on an action anyone may call, a key that is not one, a key on an action that answers a stream (400), a key used for another input (422), and a retry while the first call still runs (409).

```json
{"status": 422, "error": "idempotency_key_reused"}
```

The event holds only the status and the public error code, never what the call sent. A kept answer given again to a retry is not a refusal and records no event.

A built server records the same event for a refused input, retries not declared and a key on a stream. For a 415 and the other refusals of a keyed call it does not record it yet: that half is still open.
