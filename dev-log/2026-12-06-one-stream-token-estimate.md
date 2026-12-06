### One token estimate for a streamed answer

**Why.** When a provider gives no token count, a streamed answer's tokens are estimated from its text. A text stream estimated four characters to a token rounded down (at least one); a stream of typed items rounded up. The same answer could pass `max_tokens` as text and break it as items. Found building native typed items, filed, and fixed here.

**What changed.** Both meters in `corvid_runtime::prompt_stream` count with one function, the estimate the runtime makes for every prompt (`estimate_tokens`'s rule). A typed stream's estimate is now at most one token lower than before; a provider's own count is authoritative as it was.

**Decision.** Rounding down was kept because it is the rule every other prompt estimate in the runtime uses (selection, cost, a whole answer's tokens); a second rule for streams was the anomaly.

**Three tiers.** One rule for both tiers and both kinds of stream; nothing new for the frontend.

**Proof.** The meter's unit test of a typed stream's token limit now expects the shared estimate; the interpreter's 301 tests and the hosted typed-stream tests pass.
