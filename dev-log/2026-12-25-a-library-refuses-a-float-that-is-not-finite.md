# A library refuses a `Float` that is not finite

Readiness item 373, found with 317 (#1255).

**What was weak.** Since #1255 every `Float` a program computes is a finite number: an operation with no finite answer stops the run. A host calling an exported `extern "c"` function of a built library passes a `Float` as a raw C `double`, and the wrapper took it as it came. NaN or an infinity from the host was the one way a non-finite `Float` could enter a program, and from there it spread unchecked: a NaN passes every comparison as false, and `amount * by` with a NaN gives NaN, which 317 assumes cannot happen.

**What it does now.** The exported wrapper (`define_extern_c_wrapper` in `crates/corvid-codegen-cl/src/lowering/agent.rs`) checks each `Float` parameter after the library is entered and before the agent's observation begins. `x - x` is zero for every finite `x` and NaN for NaN and both infinities, so one subtraction and one ordered comparison tell the two apart. A value that is not finite calls `corvid_library_float_argument_refused` (`crates/corvid-runtime/src/ffi_bridge/library_float_arguments.rs`) with the value and the argument's name, and the call returns zero, as every refused library call does. The host reads why with `corvid_last_failure`: a runtime error saying

> corvid: the host passed NaN as `amount` of `scale`; a Corvid `Float` is always a finite number, so the agent did not run

and the same with "positive infinity" or "negative infinity". The agent does not run, and the host keeps running. A call nested inside another Corvid call cannot get here with a raw double from a host, so outside the outermost call the refusal stops the process with that sentence, as other failures there do.

**Decided here.**

- *Refuse, not convert.* Turning NaN into zero or an error value would be a quiet change of the host's data; the rule is refuse, never degrade.
- *Name the argument and the value's kind, not its bits.* The host knows which argument it passed; "NaN as `amount` of `scale`" is what it needs to find the line.
- *Check in the wrapper, not in the agent.* The agent's body is the same code an interpreter runs, where no host double can arrive. The wrapper is the one place a host's raw value enters.

**Both engines.** This boundary exists only in a built library: the interpreter has no exported C function a host can call with a raw double. Every other way a value enters a program (a request body, a JSON argument, a model's reply) is JSON, and JSON has no NaN or infinity, so those were already refused alike on both engines. Nothing on the interpreter changes, and no answer under `corvid serve` changes.

## Tested

- `cargo test -p corvid-runtime --test cdylib_catalog a_direct_call_given_a_float_that_is_not_finite_is_refused_before_the_agent_runs`: passes. The library's `scale(amount: Float, by: Float)` is called with NaN, positive infinity in the second argument, and negative infinity; each returns zero bits, and `corvid_last_failure` gives a runtime error naming the value and the argument. Then `scale(1.5, 2.0)` gives `3.0` with no failure. With `agent.rs` put back to `main`'s, the test fails at the first call (the answer was NaN, not zero).
- The whole `cdylib_catalog` suite, `corvid-codegen-cl --test emission`, `corvid-codegen-cl --lib` (77) and the new unit test for the sentence in `library_float_arguments.rs`.

## Not tested

- A `Float` inside a struct or list argument of an exported function: those cross as JSON, which has no NaN, so there is nothing to check; no test was added for it.
- Windows and Linux hosts: the check is target-independent Cranelift code, and CI runs the catalog on Linux.
