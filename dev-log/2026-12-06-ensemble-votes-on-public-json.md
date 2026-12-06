### An ensemble votes on the public JSON, on both tiers

**The narrowing.** The ensemble slice refused, by name, an ensemble whose answer is not text, a whole number or a boolean in native code. The vote is over each answer's text, and for any other answer the interpreter wrote its own internal value form where native code would write the public JSON, so the two tiers would have recorded different texts.

**The fix is on the interpreter.** It now writes each member's answer for the vote the way a model is shown a value: a text as itself, any other answer as its public JSON. That is the form native code writes, so the refusal is gone, and it is the form a reader of the trace expects. A side effect worth having: two members that give the same record agree however each model ordered its keys and whatever undeclared keys it sent, because both are read into the declared type first.

**What changes for an existing program.** For an ensemble whose answer is not text, the `results` and `winner` texts in the trace's `ensemble_vote` are now public JSON. Text, whole-number and boolean answers are recorded as before.

**Found and filed, with a failing program.** An ensemble whose members do not all agree lowers the winner's confidence, and the interpreter carries that by wrapping the winner as a grounded value with no sources. `review(change).to_json()` on a record answer then fails on the interpreter ("the value is Grounded<Verdict> where its type says Verdict") and works natively. This is the open question already on the roadmap about confidence riding on values; the failing program is now written there. It needs the owner's decision and is not changed here.

**Proof.** Three members answer a record prompt: two give the same record, one with its keys reordered and an extra key, and one disagrees. Both tiers record the same three public JSON texts and the same winner at two thirds agreement, and the binary releases every allocation. The driver's refusal test now checks an ensemble on a record is accepted and that `progressive` with a grounded argument, the one narrowing left, is refused by name.
