### A program reads a confidence, and a method call keeps it (confidence on values CV-3a)

**Why.** The checker knew which values came from a model (CV-2b), but a program could not ask how sure the model was, and on the interpreter a built-in method's result lost the confidence. `page(classify(t).to_upper())` passed a confidence gate that `page(classify(t))` did not: a gate skipped by an ordinary method call.

**What changed.**

- `value.confidence() -> Float` on an `Uncertain<T>` or a `Grounded<T>`. On a plain value it is an unknown method, a compile error.
- The interpreter's built-in method call carries the least confidence its receiver and arguments carry with no source, onto any result a confidence can ride on (not `Nothing`, a function or a stream). An operator already did this.
- Native code refuses `confidence()` by name, so `corvid run` picks the interpreter and `corvid build` says what is missing.

**What was tried first, and withdrawn.** The plan was to stop hiding `Uncertain<T>` from the run-time tiers. With the lowering step removed, 11 of 479 native parity tests failed in three different ways. CV-2a's pass-through arms cover layout queries, not every place native code routes on a type. Lowering therefore keeps reading `Uncertain<T>` as `T`, native code is untouched, and the interpreter stays the dynamic carrier it was. The 11 failures are recorded as CV-4's starting list.

**Decisions.**

- *The table, not a special case.* `confidence` is a row of the builtin-method table on the two wrapper types, so the checker, lowering, the interpreter and the native refusal all read one definition. Lowering resolves builtin methods against the checker's own type, because the method exists on the wrapper only.
- *"No source" is "no retrieval in the chain".* An operator's result has a derived chain that is not empty, so testing for an empty chain lost the confidence after `"x" + answer`. A test now covers that sequence.
- *Split CV-3.* Wrapping the run-time value exactly where the type says, and making the name writable, is CV-3b. Today the interpreter can carry a confidence on a value whose type is plain; that is more than the type says, and is stated in the proposal.

**Three tiers.** Backend: an agent can branch on how sure a model was. AI: the gate now holds for values computed from an answer by a method. Frontend: none yet; a screen gets the number when the JSON form lands (CV-6).

**Proof.** `crates/corvid-vm/src/tests/uncertain_values.rs` (five tests), `confidence_is_read_only_from_a_value_that_carries_one` in the checker, `reading_a_confidence_is_refused_natively_by_name` in the driver, and the spec's example compiled by the doc harness.

**Found.** `builtin_method_name` could not name a method that exists only on a wrapper once lowering had erased the wrapper, so the native refusal said "a builtin method". Fixed with the slice.
