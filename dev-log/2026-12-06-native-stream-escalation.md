### `escalate_to` in a built binary

**Why.** `with escalate_to careful` hands a streamed answer that falls below `min_confidence` to a stronger model. It was the last prompt clause `corvid build` refused outright ([native streamed prompts](../docs/proposals/native-streamed-prompts.md) NS-5b).

**What was built.**

- **One rule.** The upgrade's record (`StreamUpgrade`) and the text the stronger model is sent (the prompt's text, then the answer so far) moved from the interpreter to the runtime, in their own commit. The interpreter calls them.
- **Native.** The prompt call is given the stronger model with its own sampling and the floor. When the first answer's confidence is below the floor it selects the stronger model, records the upgrade, sends the continuation, and reports the stronger answer's confidence with both answers' tokens. The answer is then read as a stream of one item, as in NS-5a.

**Narrowed by refusing.** `escalate_to` with role messages, a history, `cacheable`, a `judged` guard, `calibrated` or `with batch` is refused by name: on the interpreter the stronger model's request then goes through the whole call path again, and native code sends the plain continuation only. Filed as NS-5c.

**Parity fix in passing.** A streamed prompt answered whole no longer charges its declared cost at the native call: the interpreter charges a streamed prompt's declared cost only where a streaming agent yields its items. Whether that is right is the open roadmap item on a streamed prompt's declared cost; the tiers now agree while it is open.

**Three tiers.** AI: a compiled service escalates an unsure streamed answer exactly as the tested program does. Backend: one record and one continuation text for both tiers. Frontend: nothing new.

**Proof.** A both-tier test: a first answer at confidence 0.3 under a floor of 0.7 is handed to the stronger model; both tiers record the same selection, upgrade, request (with the stronger model's sampling) and answer, leak-checked. A sure answer is not escalated. The first local run failed on the test's own reading of the interpreter's result (it arrives in a confidence wrapper), not on the code.
