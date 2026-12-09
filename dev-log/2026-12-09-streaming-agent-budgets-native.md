### A compiled streaming agent is held to its budget (NS-6b-3b)

**Why.** NS-6b-3a held a streaming agent's model calls to its budgets on the interpreter. Native code refused a streaming agent with a `@budget` of its own, and charged the body's spend to its reader's budgets only when the body ended. [Design](../docs/proposals/native-streamed-prompts.md#a-streaming-agents-spend-ns-6b-3).

**What changed.**
- The streaming agent's compiled entry opens its `@budget` scope around the body. The entry runs on the coroutine, so the scope sits on the body's own observation stack, and the body is held to it as it spends, as a caller's scope holds an ordinary call.
- `GeneratorStream` charges the spend since its last charge (`Spend::since`) to the scopes open where its stream is read, after every resume, not only when the body ends. Budgets around the reader see the spend at the item that made it.
- The `StreamingAgentBudget` refusal is gone. With it, NS-6b, `yield` in native code, is complete.

**Found and filed.** A native whole prompt call whose provider reports no tokens is charged $0, or the prompt's declared cost. The interpreter bounds the same call's tokens by bytes. The native test here had to report tokens so both tiers charge alike. Filed on the roadmap: native calls should charge through the same `bounded_usage` rule.

**Proof.** `a_streaming_agents_model_calls_are_held_to_its_budget` runs the same program on both tiers, and both stop at the second item's call, the one that passes $30. Without the entry's scope, the binary spends past the budget and finishes.
