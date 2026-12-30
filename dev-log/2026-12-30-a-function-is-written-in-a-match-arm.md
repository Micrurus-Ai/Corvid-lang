# A function is written in a match arm

Readiness 780, the second half. Native code refused a `match` arm, a guard or a branch of `a if condition else b` that wrote a function in place, while the interpreter ran it.

## Why it was refused

Native code runs a function written in place by lifting its body into a function of its own (`outage_lift`), so the closure is one call with the names it holds. The lifting walk reached a `match` only to lift a whole arm that can fail; an arm it kept in place, and a guard, were never walked. A function in one arrived at lowering unlifted, and `result_match::operand_supported` refused it.

## What changed

- The lifting walk goes into each arm and guard it keeps in place, as into any expression. So anything lifted elsewhere (a function written in place, `map`/`filter` written out as a loop) is lifted in an arm too.
- `operand_supported` takes a function written in place when lowering takes it: a function type native code passes and a body that is one call of its lifted function. That is the same question lowering asks (`lowering/expr/mod.rs`), not a copy of a different one.

## Found

- `?` in an arm is refused in a program but runs in a library, which lifts every arm that can fail. Filed as 782. Its refusal said the arm "holds an expression"; it now says the arm "passes a failure on with `?`".
- The test of the code generator's refusal words built a library, which lifts more than a program does, so it was checking a refusal a program would not see. It now builds the program `corvid check --native` checks.
- A bare function name is not a value in Corvid (`BareFunctionReference`), so a named function cannot be passed in an arm; nothing to widen there.

## Tested

On macOS:
- A new parity test writes functions in a guard, in arms and in both branches, holding a name the arm binds and text made at run time. It compares the interpreter's answer with a built binary's and counts allocations. It fails before the change.
- The refusal tests of the code generator and of the driver now provoke the refusal with `?` in an arm and hold its new words.
- The whole native code generation suite and the driver's library tests pass.

## Not tested

Windows and Linux, which CI runs.
