### A streaming agent's `yield` runs natively (native streamed prompts NS-6b-2)

**Why.** NS-6b-1 put generator streams in the runtime: a streaming agent's body runs as a coroutine its reader resumes. This slice compiles streaming agents onto it, so a program whose agents `yield` builds and runs as native code.

**What changed.**
- **One rule.** `corvid_codegen_cl::streaming_agent::agent_yields` says which agents are streaming agents. The ownership pass, lowering and the native ability scan all use it.
- **Ownership.** A streaming agent's refcounted parameters are `Owned`: its call returns before its body runs, so the stream keeps every argument until then.
- **Lowering** (`lowering/streaming.rs`):
  - each streaming agent gets an entry that takes the arguments from a buffer and runs the body;
  - a call to one writes its arguments into a buffer and opens the stream with `corvid_stream_generate`;
  - `yield` lowers to `corvid_stream_yield`;
  - a body that runs off its end returns a null stream.
- **The outage expansion** places its test after each `yield`. A reader that lets the stream go resumes the body with a cancellation held, and the test unwinds it by ordinary returns, releasing what is live.
- **The runtime.** A program that yields starts the runtime, whose handle a generator waits on.
- **Native ability.** A `yield` of a stream native code holds is accepted. A streaming agent with a `@budget` of its own is refused by name (`StreamingAgentBudget`) until NS-6b-3 holds its body to it.

**Found while building it.**
- *A leak.* `yield` was first lowered like an expression statement: a yielded local was retained so its binding kept its own reference. But the dataflow pass reads a yielded value as consumed, as a returned one is, and had already given a local still used later a reference of its own. Yielding a stream loop's item therefore leaked one reference per item. The both-tier leak check caught it, and a yield now hands over the reference as it is. Earlier probes yielded literals or computed values and balanced, which is why it surfaced only with `yield piece`.
- *The runtime check.* A program whose only runtime need was a generator never started the runtime. `ir_uses_runtime` now counts a `yield`.

**Three tiers.** Backend: a helper that streams computed results, model answers per item, or another stream's pieces runs compiled, pulled as its reader asks. AI: an agent that streams its progress through layers of agents runs natively end to end. Frontend: a route serving such a stream is NS-6c.

**Proof.** In `native_prompt_streams.rs`, both tiers, every native run leak-checked under the collector and, with model calls, replayed:
- `a_streaming_agent_is_read_whole_and_left_early_on_both_tiers`;
- `a_streaming_agent_calls_models_and_relays_streams_on_both_tiers`: a model call per item, and relaying a prompt's pieces;
- `a_streaming_agent_fails_into_its_reader_and_runs_on_arms_on_both_tiers`: a stream cut inside the body caught by the reader's `try`, and two readers on `parallel:` arms.

`native_ability`'s unit test pins the budget refusal. The 21 stream tests and the codegen suite pass.
