### A judge's guard in native code

**The gap.** `with judged "contains no names" min 0.9` on a prompt was refused by name in native code. The guard is how an author states what an answer must be and has it checked on every call.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-4).
- **One judge.** The scoring call and the guard's two messages moved from the interpreter to `corvid_runtime::judged_guard`. The interpreter and `assert judged` call them there; so does the native prompt export.
- **The same question.** After each decoded answer the export shows the judge what the interpreter shows it: a text answer as its text, any other answer as its public JSON. It is read back from the decoded value, not from the model's raw reply, so a key the type does not declare is not shown to the judge on either tier.
- **The same outcomes.** A score below the floor releases the decoded answer and is an unusable reply: `with repair N` retries with the verdict as feedback, and with no attempt left the call fails with it. A judge that cannot be asked, or answers with no score, stops the call; it is never read as a pass.

**Three tiers.** AI: a compiled service holds its answers to the stated criteria exactly as the tested program does, and each judge call is in the trace and the cost. Backend: a guarded prompt's recording replays on either tier. UI: nothing new.

**Proof.** One program with `with repair 1` and a judged record answer runs on both tiers against a judge that scores 0.8, once with a floor of 0.5 and once with 0.9. Both tiers record the same model calls in the same order: two when it passes (the judge shown the decoded record), four when it fails (answer, judge, the retry carrying the verdict, judge), and both then fail naming the score, the floor and the criteria. The passing binary releases every allocation.
