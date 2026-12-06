### `progressive` stages in native code

**The gap.** `progressive:` asks a cheap model first and a stronger one only when the answer is not confident enough. Native code refused it by name, so the clause that saves the most money ran on the interpreter only.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-7).
- **The export loops over stages.** Its attempt loop is now inside a loop over the prompt's stages; a prompt with none is one stage with no threshold, so every other prompt takes the same path as before. For each stage the export records the selection with its stage number, asks with the prompt's repairs, and compares the answer's confidence with the stage's threshold. An answer that falls short is released and the next stage is asked.
- **The compiler writes the stage list** as JSON, with each stage's model's resolved sampling, since sampling is known at compile time and the runtime has no model declarations to resolve it from.
- **The answer's confidence** is the model's own, never above what the prompt declares.
- **The records are the runtime's.** `ProgressiveEscalation` and `ProgressiveExhausted` are written by two runtime methods that the interpreter now calls too.

**Narrowed, and said so.** On the interpreter a progressive answer's confidence is also bounded by its grounded arguments' own. The native call does not read those yet, so a progressive prompt with a grounded argument is refused by name and runs on the interpreter. Filed in the proposal with what stronger looks like.

**The refusal list reads types now.** `native_prompt_refusal` takes the program's types so it can tell whether an argument holds a grounded value, by the two questions the JSON mapping already answers (a type that can be encoded but not decoded holds one). The scan and the lowering both pass them.

**A test tool.** The stand-in model reports a confidence for a prompt's answers when `CORVID_TEST_MOCK_LLM_CONFIDENCE` names one.

**Three tiers.** AI: a compiled service escalates between models at the same confidence as the tested program, and every escalation is in the trace. Backend: one loop and one set of records for both tiers. UI: nothing new.

**Proof.** Two progressive prompts run on both tiers: one whose 0.6 falls short of its first stage and passes its second, one whose 0.2 falls through to its last. Both tiers record the same selections, escalations, exhaustion and sampling in order, and the binary releases every allocation, the discarded answers included.
