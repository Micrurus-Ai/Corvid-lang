### One meter for a streamed answer

**Why.** A streamed prompt's answer is held to three things as it arrives: its token limit, its confidence floor, and its cost, charged once on the last chunk. The interpreter did this inside the task that feeds its stream. Native streamed prompts ([proposal](../docs/proposals/native-streamed-prompts.md)) need the same rule, and a second copy would be the place the two tiers come to disagree about when a stream stops.

**What was built** (NS-1). `corvid_runtime::prompt_stream::PromptStreamMeter` takes each chunk a provider sends and answers the chunk as the program receives it (its text, the tokens it added, its confidence, its cost) or why the stream stops (`TokenLimit`, `ConfidenceFloor`). The interpreter's live text stream now calls it and maps a stop to its own error.

**Shaped differently from the plan.** The proposal described a stream wrapped around the provider's. A meter that is handed chunks is simpler and serves both callers: the interpreter feeds it from a task, and a native `next` will feed it one chunk at a time, with no stream type shared between them.

**No behaviour change.** The rule is the one the interpreter had, moved: tokens counted across the answer, a provider's own count authoritative, four characters to a token otherwise; a chunk with no text that is not the last is not delivered.

**Three tiers.** Nothing visible yet. This is what lets a compiled service stop a stream at the same chunk, for the same reason, as the tested program.

**Proof.** Three unit tests of the meter: tokens across the answer and cost on the last chunk; a provider's count replacing the estimate; a stream stopping at the chunk that breaks each limit. The interpreter's 301 tests, its stream tests among them, pass unchanged.
