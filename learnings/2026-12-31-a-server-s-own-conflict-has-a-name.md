# A server's own conflict has a name in the clients

A refusal thrown by a generated client has `code`, the server's own name for it, in TypeScript (`CorvidError`) and Python (`CorvidHTTPError`). `call_stopped_part_way` says the first call with your `Idempotency-Key` stopped before it answered and may have done part of its work: look at what it did before you send it again with a new key.

A `Conflict` that your action returns has the same status, `409`. It is not thrown: it is the action's `Err`, as before.
