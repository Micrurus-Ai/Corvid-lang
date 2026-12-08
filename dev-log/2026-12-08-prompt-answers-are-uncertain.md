### A prompt's answer is `Uncertain<T>` in the checker (confidence on values CV-2b)

**Why.** A model's answer has a confidence, and the language already acts on it at a confidence gate. The compiler did not know which values carry one, so native code had nowhere to keep it and no program could be refused for losing it. CV-2a added the type; this slice makes the checker produce it and carry it.

**What changed.** A prompt declared `-> T` is called at `Uncertain<T>`. An operator, a built-in method, a field read, an index, a loop item and a pattern binding on an uncertain value give an uncertain result, by the rule sources and the untrusted mark already follow. Conditions take an `Uncertain<Bool>`. Every place a value and its slot differ by the wrapper is recorded for the slices that unwrap there (CV-3) and that refuse a confidence lost before a gate (CV-5).

**Decisions.**

- *A plain value fits where an uncertain one is held.* CV-2a refused it. That broke rule 2 of the design: `label = classify(ticket)` then `label = "unknown"` would stop compiling. A plain value is one the program is sure of, which invents nothing. An untrusted value still does not fit, and an uncertain value beside a plain one joins as uncertain whichever is written first.
- *Both tiers are untouched, in one place.* Lowering reads every `Uncertain<T>` as its `T` (`types_without_uncertain`, and the declared-type walk). The alternative, teaching the interpreter and native code each to pass the wrapper through, is many places to forget one; CV-3 and CV-4 remove the one step instead.
- *The name is not writable yet.* A route declaring `Uncertain<T>` today would be served as its `T` and change shape at CV-6. Moved to CV-3, where each boundary carries it or refuses it by name.
- *One enumeration of slot sites.* The recorder that notes a `Grounded<T>` read as `T` now also notes a confidence conversion, so the two lists cannot enumerate different sites.

**Three tiers.** Backend: nothing runs differently yet; the type is in hovers and error messages. Frontend: none yet; the JSON form is CV-6. AI: the checker now knows, at every expression, whether a model's uncertainty rides on the value, which is what the native gate (CV-4) and the gate rule (CV-5) are built on.

**Proof.** `crates/corvid-types/src/tests/uncertain_answers.rs`: the type at the call and after each kind of operation; an uncertain argument or index marking a plain receiver's result; pattern bindings and arm order; a program that never mentions confidence (reassignment, mixed lists, a mutating method, `to_json`, a plain parameter); the recorded conversion site; a streaming prompt. The checker, lowering and interpreter suites pass. `corvid check` over all 322 `.cor` files in the repository: the only changed messages are three deliberate rejections.

**Found.**

- An operator on a `Tainted<Grounded<T>>` operand was refused as a type mismatch, because the grounding was looked for only outermost. The shape sites now read `Type::bare()`, which strips the three wrappers in any order, and the grounding is found under the mark. No test builds that operand yet, since it needs a source that is both grounded and untrusted.
- An imported prompt's answer is not grounded or marked untrusted by its effect row, as a local prompt's is (`checker/import_call.rs`). Filed on the roadmap; not changed here.
