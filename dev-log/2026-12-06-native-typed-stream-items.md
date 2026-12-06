### Typed items from a native stream

**Why.** `Stream<Review>` yields each review as the model finishes writing it. A built binary read only text streams ([native streamed prompts](../docs/proposals/native-streamed-prompts.md) NS-4).

**What was built.**

- **One rule.** Reading a typed answer (count its tokens against the limit, hand over each item as its text completes) moved from the interpreter to `corvid_runtime::prompt_stream::PromptItemMeter`, as a pure move in its own commit.
- **Native.** The prompt call asks for `{"items": [...]}` through `prompt_reply_schema`, the schema rule every tier reads, and passes the item type's decode plan. The stream decodes one item when the loop asks, with the decoder a whole-answer call uses. The loop variable takes the item's type, a whole number or a record alike.

**Decision: decode an item when the loop asks for it, not when its chunk arrives.** Decoding on arrival would build values a loop that leaves early never reads, and would have to release them. Decoding on demand keeps what the loop sees the same: a malformed item fails after the items before it were read.

**Found and fixed** (own commit, unit tests): a typed stream ignored `min_confidence` on the interpreter; a malformed item was named by the count of items its chunk completed instead of its own place.

**Found and filed:** a text stream and a typed stream estimate tokens differently when the provider gives no count.

**Refused by name:** a typed stream `with repair` or with a grounded argument, which the interpreter answers whole; a stream of partial snapshots or of grounded or untrusted items.

**Three tiers.** AI: a compiled service streams structured results under the same limits. Backend: one reader and one decoder for both tiers. Frontend: nothing yet; serving a stream from a native route is NS-6.

**Proof.** Both-tier tests: records and whole numbers with the same recorded call and answer, leak-checked; a malformed second item failing alike with and without `try`. Two unit tests of the meter. The scan test covers the new refusals.
