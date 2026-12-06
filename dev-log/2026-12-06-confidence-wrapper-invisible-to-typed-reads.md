### A value that carries a confidence is read as its type

**The bug.** The interpreter carries a model answer's confidence, when it is below 1.0, by wrapping the value as grounded with no sources. A value whose type says `Verdict` could then be a grounded `Verdict` at run time, and every read that trusted the type went wrong: `.to_json()` and a served response failed ("the value is Grounded<Verdict> where its type says Verdict"), a built-in method the checker typed plain failed with a type mismatch, a table column refused it, and equality, `contains` and a map lookup silently missed, because a wrapped value was never equal to a plain one. Found by an ensemble whose members disagreed; it affects any prompt whose effect declares `confidence:` below 1.0.

**The owner's decision** (2026-12-06): confidence keeps riding on values, and is built properly. [Confidence on values](../docs/proposals/confidence-on-values.md) is the design; this is its first slice, CV-1, which has no syntax and waits on no review.

**What this slice does.** A read that goes by a plain declared type reads the value inside a grounded wrapper (`Value::ungrounded`):
- the strict JSON writer's readers, every one but the reader for a `Grounded<T>` type;
- equality, where a wrapped value now equals the same value unwrapped, as two wrapped values already equal each other whatever their sources, and the map key hash, which follows equality;
- a built-in method's operands, when the checker typed the call plain and the operand's own type is plain;
- a table column.

A value whose type is `Grounded<T>` is untouched: `doc.to_json()` still writes its sources.

**What it does not do.** It does not change where confidence flows or what reads it; the wrapper still exists under a plain type. That ends with the later slices, when a value is wrapped exactly where its type says so. Native code is unchanged and still carries no confidence on a plain value.

**Three tiers.** Backend: a served response, an action's answer and a table write no longer fail because a model was unsure. UI: a screen receives the value it was promised. AI: an assistant's tool arguments compare and look up correctly when they came from a model.

**Proof.** One program builds a report from two answers at 0.6 confidence and reads them every way: a record written as JSON, `contains`, a map lookup, list equality and a method call. Run against the interpreter without the fix, it fails; with it, it passes. 301 interpreter tests are unchanged.
