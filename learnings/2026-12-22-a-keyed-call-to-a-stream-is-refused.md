# A keyed call to an action that answers a stream is refused

In a program that declares `retries answered for:`, `corvid serve` refuses a call with an `Idempotency-Key` to an action that answers a `Stream<T>`, before the action runs, as a built server does: `400 retry_key_on_a_stream`, "a call that answers a stream cannot be retried by key; send it without `Idempotency-Key`". A stream is sent as it is made and is not kept to be sent again. Nothing is kept, so the same call again gets the same refusal. Before, `corvid serve` read the whole stream, kept it and sent it in one piece, and a stream with no end never answered.

The application contract says which actions take a key: an action that does has `"retry_key": "Idempotency-Key"`, and OpenAPI lists the header on its operation. An action that answers a stream, or needs no sign-in, has neither. `corvid act --server` reads it, so it sends a key only to an action that takes one and calls a streamed action once, without a key.
