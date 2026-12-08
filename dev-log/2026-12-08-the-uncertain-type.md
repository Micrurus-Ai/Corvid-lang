### `Uncertain<T>` exists in the checker (confidence on values CV-2a)

**Why.** A model's answer carries how sure the model was. The design ([confidence on values](../docs/proposals/confidence-on-values.md)) makes that visible in types as `Uncertain<T>`, so both tiers can lay it out and the compiler can refuse a program that loses a confidence on the way to a gate. Its review window with frontend development ended on 2026-12-08 with no answer written, so building started, as the rule allows; the name and the JSON form can still be revised on both sides.

**Split in two.** Adding a type touches every place that handles types, about a hundred of them. Doing that together with the rule that changes every prompt call's type would put two kinds of risk in one change. So:

- **CV-2a, this change:** the type is in the model, with an answer everywhere. Nothing can write its name or produce a value of it. No program changes.
- **CV-2b, next:** a prompt's answer becomes `Uncertain<T>`, and the name can be written.

**The answers given.**

- It displays as `Uncertain<T>`, is found and rewritten inside other types, and has a `certain()` that strips it, as `ungrounded()` and `untainted()` strip theirs.
- It is assignable to its value, silently, as `Grounded<T>` is. A plain value is never assignable to it: nothing invents a confidence.
- Where a wrapper is only passed through to the type inside (native layout queries, the JSON plan, the schema a model is shown, table columns, the printed result), it passes through. The JSON form that carries the confidence is CV-6, after frontend review; until then it is written as its value.
- Where the untrusted wrapper has rules of its own in the checker (operators, methods, loops, patterns, calls), nothing was added. Those are CV-2b's, and they are different rules: an untrusted value never becomes plain, and an uncertain one does.

**How the places were found.** From the list of every place `Tainted<T>` is handled, each read and sorted into "passes through" or "has its own rule". Then the compiler: one exhaustive match had been missed, the rule for whether a type has a JSON form.

**Three tiers.** Nothing reaches a tier yet. The point of the split is that the step that does can be read on its own.

**Proof.** `an_uncertain_value_goes_where_its_value_is_wanted`, `an_uncertain_type_is_seen_inside_another_and_stripped_to_its_value`, the JSON plan's round trip with an uncertain value's type in it, and the 622 tests of the checker, the public JSON mapping and the prompt format, unchanged. The workspace compiles with every test target.
