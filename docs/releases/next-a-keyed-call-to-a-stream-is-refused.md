# A keyed call to an action that answers a stream is refused

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

In a program that declares `retries answered for:`, a call with an `Idempotency-Key` to an action that answers a `Stream<T>` is refused by `corvid serve` before the action runs, as a built server already refuses it:

```text
400 {"error": "retry_key_on_a_stream", "detail": "a call that answers a stream cannot be retried by key; send it without `Idempotency-Key`"}
```

The action does not run, nothing is recorded in the person's history and nothing is kept, so the same call again gets the same refusal.

| | before | now |
| --- | --- | --- |
| `corvid serve` | ran the action, read the whole stream into memory, kept it, and sent it in one piece; an endless stream never answered | `400 retry_key_on_a_stream`, before the action runs |
| a built server | `400 retry_key_on_a_stream` | unchanged |

The application contract now says which actions take a key: each one that does has `"retry_key": "Idempotency-Key"`, and OpenAPI lists the header on that action's operation. An action that answers a stream, or needs no sign-in, has neither. `corvid act --server` sends a key only to an action that takes one, so it calls a streamed action once, without a key, and the stream is sent.

## Why

A stream is sent as it is made. Keeping it to send again meant it was not streamed at all, and a stream with no end never answered.

## Who is affected

A client that sends `Idempotency-Key` on every call, including calls to actions that answer a stream. Under `corvid serve` it got the whole stream at once; now it gets `400`.

## What to do

Send a call to an action that answers a stream without `Idempotency-Key`. A client can read the contract's `retry_key` for each action, or the header on the action's OpenAPI operation, to know which calls take one.
