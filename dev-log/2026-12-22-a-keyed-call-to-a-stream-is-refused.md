# corvid serve refuses a retry key on a streamed action

Readiness 295 (#1191), serve's half of 288, decided with the built-server side.

**What was wrong.** `corvid serve`'s `answered_once` admitted a keyed call to an action that answers a `Stream<T>`, read the whole stream into memory with `to_bytes`, kept it and sent it in one piece. The stream was not streamed, and a stream with no end never answered. A built server already refused the call, `400 retry_key_on_a_stream`.

**What.**

- `ActionEndpoint` knows whether the action answers a stream (`streams`, from the action's return type, the test the native route runner makes). `answered_once` refuses a keyed call to it through `RetryRefusal::KeyOnAStream`, the variant whose status and words a built server answers with, after the check that the program declares `retries answered for:` and before the key is admitted, the order a built server uses. The action does not run and nothing is recorded or kept. Refusals now go through one `refused` function.
- The contract says which actions take a key, from one rule, `ContractRetries::key_for`: an action that needs a sign-in and does not answer a stream has `"retry_key": "Idempotency-Key"`. Absent, a key is refused. OpenAPI lists the `Idempotency-Key` header on that action's operation only, with how long answers are kept.

**The three tiers.** The backend refuses; the contract and OpenAPI tell a page's client and an outside client which calls take a key, so neither has to learn it from a `400`. The MCP tool list says nothing about retry keys and an assistant's call carries none, so nothing changed for assistants. `corvid act --server`, a client of the contract, is where the change would have broken something:

**Found and fixed in the same change.** `corvid act --server` sent a key on every call to a server that declares retries. With serve's new refusal, it would have been refused when calling a streamed action. It also sent one to an action that needs no sign-in, which both servers refuse. It now sends a key only where the contract lists `retry_key` for the action.

**Tested.**

- `a_retried_call_is_answered_once_on_both_servers` (2 tests): the keyed streamed call is sent twice to each server. Both get the same status, media type and body, `400 retry_key_on_a_stream`, the second as well as the first (nothing kept, no replay), and the person's history did not grow. Without the key the stream is sent (`200 text/event-stream`) on both. With the serve change reverted, the test fails: `corvid serve` answered the first keyed call `200` with the whole stream in one piece, and the second with the kept stream marked `Idempotent-Replayed: true`.
- `act_remote`: `corvid act --server` calls a streamed action and gets the stream. With the `act` change reverted (and serve's kept), it fails with `400 retry_key_on_a_stream`.
- corvid-abi unit tests: `each_action_says_whether_it_takes_a_retry_key`, `only_an_action_that_takes_a_retry_key_lists_one`.
- `serve_retried_calls` unchanged and passing.
- Not tested: Windows and macOS (CI runs them); a durable action that answers a stream with a key (refused by the same check, no test).
