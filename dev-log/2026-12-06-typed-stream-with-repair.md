### A typed stream `with repair`, in a built binary

**Why.** `with repair N` asks the model again when its answer does not fit its type. On a stream of typed items the interpreter answers whole, because an item already handed to the loop cannot be asked for again. A built binary refused the clause on a typed stream by name.

**What changed.** The rule that says when a streamed prompt needs its whole answer (`IrPrompt::stream_needs_whole_answer`) now includes a stream of typed items with a repair. The interpreter had this as a separate condition beside the rule; it now reads the rule alone. Native code, which reads the same rule, answers such a prompt through the ordinary call, whose repair loop already matches the interpreter's, and hands over the repaired list's items (the path #312 built).

**One rule for "streams typed items".** Stating the new case needed the test for a typed stream inside the IR, where `corvid_prompt_format::streamed_item` (which depends on the IR) could not be called. It now lives once, in the IR, and the prompt-format crate re-exports it. No second copy.

**Three tiers.** AI: a compiled service repairs a malformed structured stream as the tested program does. Backend: one rule fewer beside the shared one. Frontend: nothing new.

**Proof.** A both-tier test: the first answer's second item is malformed, the second answer is mended; both tiers make exactly two calls, no item of the broken answer reaches the loop, and the binary leaks nothing. The other fourteen stream tests pass unchanged. The first run failed two older tests through my test adapter (its streaming path read a reply I had just made parse as an object), not through the code.
