# Every method runs in a match arm

Readiness 776, found by an AI tester on today's nightly. Native code refused a `match` arm, a guard or a branch of `a if condition else b` that called a method outside a fixed list (`result_match::operand_supported`), such as a list's `contains`, while the interpreter ran it.

## What changed

An arm takes any method whose receiver and arguments it takes. Whether native code runs the method at all is asked where it is asked for any expression: `native_ability` when the program is checked, and the method's own lowering. One list of native methods now decides this in an arm as well as outside one, where before an arm kept a shorter copy of it.

## Why this is safe

The list existed for two reasons, and both were checked before it went.

- **Temporaries.** Every expression that holds a temporary on the list released at return cuts that list back when it is done, so nothing an arm makes outlives it.
- **References.** An arm's read of a name takes its own reference, which the method must give back. The parity tests run each method with text and lists made at run time, under the leak detector, and every allocation was released.

## Tested

On macOS:
- Six new parity tests compare the interpreter's answer with a built binary's and count allocations. Four fail before the change. They cover:
  - `contains` choosing a branch;
  - a slice, join and length of a list;
  - a method in a guard;
  - an `Option`'s and a `Result`'s methods, and reading a number from text;
  - text's methods;
  - a map's methods, `ok_or` and `to_json`.
- The test of the refusal's words now provokes it with a map built in a branch, which native code still refuses, and keeps the same words.
- The whole native code generation suite and the driver's library tests pass.

## Not tested

Windows and Linux, which CI runs.

## Filed

780: building a map or writing a function in place in an arm is still refused.
