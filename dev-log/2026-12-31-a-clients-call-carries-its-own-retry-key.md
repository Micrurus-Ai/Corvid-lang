# A generated client's call carries its own retry key

A server that declares `retries answered for:` runs a call once per `Idempotency-Key`. The generated clients could read the server's answers about a retry, and had no way to send the key.

**What changed.** The generated method of an action whose contract has a `retry_key` takes one as an optional last argument: `api.buy(ticket, { retryKey })` in TypeScript, `client.buy(ticket, retry_key=key)` in Python. No other method has the argument, so a key the server would refuse is a mistake the editor shows.

**Decisions.**

- *Named, not positional.* `api.buy(ticket, key)` is shorter, and reads as a second value of the action.
- *The program makes the key.* A client that made one by itself would make a new one when the program calls again, which is the retry that must not run twice.
- *An empty key is sent, and refused.* Dropping it would let a caller believe the call is protected.
- *A call with a key does not use a page's live connection,* whose message has no place for a key. It is a request of its own.
- *An action with an input of the same name keeps it,* and the argument gets an underscore.

**Compatibility.** The argument is optional and last, so calls written before compile and send what they did.
