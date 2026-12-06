### `cacheable` prompts in native code, and a plan for the other clauses

**The gap.** A native binary refuses any prompt that uses one of eleven clauses, by name, so the programs that control cost and quality most carefully run on the interpreter only. This is on the launch track.

**The plan.** [The remaining prompt clauses](../docs/proposals/native-prompt-clauses.md) surveys where each clause lives and orders eleven slices, cheapest first. One rule for all of them: the runtime does the work once and both tiers call it; nothing is copied into generated code; each slice proves itself by comparing the two tiers' traces.

**NC-1, built here: `cacheable`.** The prompt export takes one more argument. The first attempt goes through the runtime's prompt-response cache, the path the interpreter takes; a repair retry never does, as on the interpreter. The runtime gained a public entry for a borrowed request with the flag; the cache itself was already there.

**Narrowed, and said so.** `with provider_cache` was refused together with `cacheable` under one message. It is still refused, now by its own name, and is NC-2: it needs a way to see what a built binary sends to a provider before it can be proven.

**Three tiers.** AI: a compiled service asks the model once for a repeated question, as the tested program does. Backend: the cache lookups are in the trace on both tiers, in the same order. UI: nothing new.

**Proof.** One program calls a cacheable prompt twice with one argument and once with another, on the interpreter and as a native binary. Both record miss, hit, miss with the same model calls; the binary, given a different answer for each call the model is asked, returns the first answer twice and the second for the new argument, with every allocation released.
