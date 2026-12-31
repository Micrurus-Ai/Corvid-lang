# An answer is kept for the declared time from when it answered

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed: a slow call's retry ran the action again

**An action call's answer is kept for retries for the declared time from when it answered, as the reference says.** Before, the time counted from when the call arrived. A call sent with an `Idempotency-Key` that took longer than the server's `retries answered for:` answered into a store that already counted it as old, and a retry sent just after ran the action a second time. Now the retry gets the kept answer, marked `Idempotent-Replayed: true`, on `corvid serve` and on a built server alike, and the key is free once the declared time has passed since the answer.
