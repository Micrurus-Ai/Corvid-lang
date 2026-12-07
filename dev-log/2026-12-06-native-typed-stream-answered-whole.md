### A typed stream that names its model, in a built binary

**Why.** `Stream<Review>` with a `route` (or a `rollout`, `progressive` stages, `cacheable`, a `judged` guard, `calibrated`) is answered whole on the interpreter and read item by item. A built binary ran a text stream answered whole (NS-5a) and a typed stream read live (NS-4), and refused the combination by name ([native streamed prompts](../docs/proposals/native-streamed-prompts.md) NS-5c).

**What was built.**

- **One rule for the answer's shape.** A typed stream's whole answer is `{"items": [...]}`, read as its list. That unwrapping moved from the interpreter to `corvid_prompt_format::whole_answer_json`, beside the schema that asks for the shape, as a pure move in its own commit. The native call reads it through the same crate, which the runtime now depends on.
- **Native.** The prompt call decodes the answer as a list of the stream's item type and reports its confidence and tokens, as for a text stream answered whole. `corvid_stream_of_items` holds the answer to `max_tokens` and `min_confidence`, then hands the list's items over one at a time, giving the loop its own reference to each. The list type's information is collected for every prompt that streams items, since the program never writes that list type itself.

**Decision: hold the list, not a queue of items.** The stream keeps the decoded list and an index. A queue built up front would take a reference to every item whether or not the loop reads it; a loop that leaves early then has nothing extra to release.

**Narrowed by refusing:** `escalate_to` on a stream of typed items (what the stronger model is shown of a list is not settled natively), and the cases NS-5c still lists.

**Three tiers.** AI: a compiled service streams structured results from a routed model. Backend: one more shared rule, and one fewer refusal. Frontend: nothing new.

**Proof.** A both-tier test: records and whole numbers from routed typed streams, a loop that leaves after one item, the same recorded calls on both tiers, the leak count; and an answer that is not a list of items refused with the same reason on both.
