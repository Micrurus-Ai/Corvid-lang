### An agent hands a prompt's stream to its caller natively (native streamed prompts NS-6a)

**Why.** "Widen native streams" was the next roadmap item. Its largest part, NS-6 (streams that leave their agent), was waiting on whether native code needs a producer task feeding a compiled loop. Splitting it showed that one third needs none. A native stream is a refcounted heap value its reader pulls item by item. Handing it back from an agent moves that value to the caller, whose `for` loop pulls exactly as it would from a local.

**What changed.**
- `native_ability` accepts an agent whose return type is a stream native code holds (`native_stream_type`: text or typed items), and a call to an agent whose answer is one. Codegen, ownership and the loop needed no change: the stream already crossed calls as a heap value.
- The refusal names what is left: a stream an agent yields, one a route serves, a stream in a list or a record, and the stream operators.
- The entry agent still cannot return a stream natively, since the command line has no form to print one. It is refused there by name, and `corvid run` falls back to the interpreter.

**Behavior worth knowing.** A stream handed back and never read is dropped when its last owner lets go. Its request is cancelled and it is recorded with what it received, nothing.

**Three tiers.** Backend: a helper agent can open and configure a stream and return it, the usual way to factor streaming code, without leaving native code. AI: an agent that streams a model's answer through layers of agents runs compiled end to end. Frontend: nothing yet; a route serving a stream is NS-6c.

**Proof.** `native_prompt_streams.rs`, both tiers, every native run leak-checked under the collector and replayed:
- `an_agent_returns_a_stream_its_caller_reads_on_both_tiers`: a stream passed through two agents and read whole, one left after its first piece, and one returned and never read, with the recorded results of all three;
- `an_agent_returns_a_stream_of_typed_items_on_both_tiers`.

`native_ability`'s unit tests now pin that a returned stream is native while the entry agent's is refused by the command line, and that a stream of streams stays on the interpreter.
