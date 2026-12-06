### A streamed prompt that names its model, in a built binary

**Why.** A streamed prompt with a `route`, a `rollout` or `progressive` stages was refused by `corvid build`. Most real streamed prompts name their model, so most stayed on the interpreter ([native streamed prompts](../docs/proposals/native-streamed-prompts.md) NS-5a).

**The decision.** The interpreter does not stream such a prompt from the provider: it makes the whole-answer call, with every clause applied, and delivers the answer as a stream of one item, held to `max_tokens` and `min_confidence` first. Native code does the same, considered against streaming from the provider and choosing the model mid-stream. That would be a different program from the one the interpreter runs, and a recording made on one tier would not replay on the other. If mid-stream behaviour is wanted, it changes both tiers together.

**What was built.** The native prompt call writes the answer's confidence (the model's, never above the prompt's declared one) and its tokens (the provider's count, or the estimate from the answer's text) beside the answer, as the interpreter computes them. `corvid_stream_of_answer` wraps the answer in a stream that yields it once, or fails at its first item with the limit it broke. The loop, the ownership rules and `try` are unchanged.

**Refused by name, filed as NS-5b and NS-5c:** `escalate_to`; an `ensemble` or `adversarial` streamed prompt; a stream of typed items with one of these clauses; a streamed prompt answered whole with a grounded argument, whose confidence depends on the argument's own.

**Three tiers.** AI: a compiled service runs a streamed prompt that routes between models. Backend: the same call path as every other prompt, so every clause on it already matches the interpreter. Frontend: nothing new.

**Proof.** A both-tier test: a routed and a staged streamed prompt read as one item with the same recorded calls, leak-checked; an answer over its token limit and one below its confidence floor failing with the same reason on both. Local tests passed on the first run.
