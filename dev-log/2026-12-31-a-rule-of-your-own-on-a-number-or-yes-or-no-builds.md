# A rule of your own on a number with a point, or on a yes-or-no, builds

## What it is

A calc rule's refusal hands the runtime the refused value to show as public JSON (`corvid_rule_refused`), which reads it from one 64-bit word. A `Float` field's value is an `f64` and a `Bool` field's an `i8`, and they were passed as they were, so the generated code failed Cranelift's verifier and the build stopped with an internal error. The value now goes through `value_word`, as every other value the runtime reads from one word does.

## Found on the way

Seven places wrote the same widening by hand (the JSON encoder's four, a stream's item, a job's argument, a rule check); the refusal was an eighth that left it out. A refactor commit before this one makes them all call `public_json::value_word`, so the next place calls it too.

## Tested

On macOS: the new `a_rule_on_a_float_or_a_bool_holds_on_both`, which failed to build before the fix; it builds an accepted value and stops on a refused `Float` and a refused `Bool` with the same sentence on both engines. The rest of `calc_rules_native` (6); `corvid-codegen-cl`'s library tests (88); the refinement, rule, stream and JSON parity tests (43).

## Not tested

- A calc rule on a `Float` or `Bool` parameter, a route's input or an action's input; each reaches the runtime by its own path.
- Linux and Windows, until the pull request's run.
