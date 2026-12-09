### A confidence ends where the type says, and losing one before a gate is a compile error (confidence on values CV-3c with CV-5)

**Why.** The interpreter carried a confidence on a value whose type was plain. `relay(classify(x))` with `agent relay(label: String)` handed `label` the answer's confidence, and a gate inside `relay` read it. The type did not say so, and a compiled binary cannot do it: a plain `String` has nowhere to keep one. The two tiers disagreed about whether a gate asks a person.

**What changed.**

- *Run time.* Where an `Uncertain<T>` is read as a plain `T`, the value is the plain one. The checker records those sites (`confidence_dropped_sites`); lowering wraps each in `UnwrapGrounded` around a value whose IR type is plain; the interpreter drops a confidence that has no source there. An argument to a tool or a prompt is not a site: the gate and the prompt's effect read it first.
- *Compile time.* In a file where any agent reaches a confidence-gated effect (read across modules by the effect analysis), such a conversion is `E0264`, at the place it happens. A condition is exempt.
- *The explicit form.* `value.ignoring_confidence()` gives the plain value and is lowered to the same node.

**Decisions.**

- *One slice, not two.* The run-time rule alone would have made a gate behind a plain parameter stop asking, silently. The compile error ships with it.
- *No native change.* `UnwrapGrounded` around a non-grounded value is already "the value itself" in native lowering and in every native analysis, so reusing it kept the native code generator untouched. A new builtin kind would have needed an arm in each of them. The WebAssembly backend was the exception: it refused the node outright, so every program returning a prompt's answer stopped building for the web. CI caught it (five tests); the backend now runs the conversion as the value itself. I had run the native suite and not the WebAssembly one.
- *File-wide, not per agent.* The design said "in an agent that can reach a gated tool". A helper that returns the answer as plain reaches no gate, and is exactly where the confidence is laundered, so the rule covers the file.
- *Conditions are not losses.* `if label == "urgent"` consumes an `Uncertain<Bool>`. Refusing it would put `ignoring_confidence()` on nearly every branch.

**Breaking, on purpose.** A program with a confidence gate that passes a model's answer through a plain slot stops compiling, with the fix in the message. No `.cor` file in the repository is affected. Three interpreter tests that expected a confidence on a `-> String` return now declare `-> Uncertain<String>`.

**Three tiers.** AI: a gate reads the same confidence interpreted and compiled, and cannot be skipped by a plain parameter. Backend: the conversion is visible in source where it matters. Frontend: none yet.

**Proof.** Checker: `a_confidence_lost_before_a_gate_is_a_compile_error`, `a_confidence_kept_read_or_dropped_on_purpose_is_accepted`, `without_a_gate_a_confidence_is_dropped_silently`. Interpreter: `a_confidence_ends_where_the_type_says` (the gate asks when the parameter is `Uncertain<T>`, and does not after `ignoring_confidence()`). The native parity suite, since lowering now emits the node in every program that returns a prompt's answer.

**Not covered, and filed in the proposal.** A conversion inside a list or an option; a `Grounded<T>` read as `T`, which still carries its confidence on the interpreter; a route's body, which is not an agent the effect analysis summarises.
