### A streaming agent's model calls are held to its budget on the interpreter (NS-6b-3a)

**Why.** Designing NS-6b-3 found that on the interpreter a streaming agent's body reached no budget. It ran in a fresh sub-interpreter in the stream's producer task. Its `@budget` counted only the carried costs of the chunks it yielded, so a model call per item was charged to a count no budget read. It had no enclosing budgets, so the budgets around its caller never saw it either. Only the compile-time priced bound held such a program, and only when every call's tokens were bounded. [Design](../docs/proposals/native-streamed-prompts.md#a-streaming-agents-spend-ns-6b-3).

**What changed.**
- **Held as it spends.** The producer's sub-interpreter starts inside the caller's budgets (`budgets_for_callee`), at what was spent under each when the stream was opened, and with the agent's own `@budget` as its `cost_budget`. So `charge_cost` stops the body at the call that would pass any of them, which reaches the reader as the stream's failure.
- **Counted for the caller.** What the body spends is added to a shared count:
  - its own charges;
  - the agents it calls;
  - the carried costs of relayed chunks.

  The interpreter that called the streaming agent folds that count into its spend before each of its own charges and when its body ends. So the caller's later checks, and the spend it passes up, include the body's.

**Not in this slice.** Native code (NS-6b-3b): the agent's scope in its entry, spend charged per resume, and lifting the refusal. Read-ahead: the interpreter's producer can make the next item's call before the reader asks for it, so its budget can stop one item earlier than a reader read.

**Three tiers.** Backend and AI: a streaming agent that asks a model per item, the common shape for streamed summaries, can no longer spend past its own budget. Frontend: nothing changes.

**Proof.** `a_streaming_agents_model_calls_are_held_to_its_budget`: the body stops at the second item's call, the one that passes $30, with two calls in the usage ledger. Without the own-budget hold it returns all three titles.
