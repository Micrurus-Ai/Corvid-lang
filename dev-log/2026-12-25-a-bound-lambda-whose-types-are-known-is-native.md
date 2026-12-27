# A bound lambda whose types are known is native

`main` was red after #1355. That change lets the checker fix a bound lambda's parameter types from its calls. So the driver's test that native code refuses `loud = text -> text + mark` called as `loud("a")` failed: native code now runs it.

## What changed

- `native_ability::tests::a_lambda_bound_without_a_type_is_refused_saying_what_to_write` now binds a lambda the checker still cannot type: its call's argument is a call. The refusal and its words do not change.
- A new test, `a_lambda_bound_without_a_type_is_native_when_its_calls_fix_it`, holds that the case the checker types is native.
- A new parity test, `a_lambda_bound_without_its_type_is_called_by_it`, runs on the interpreter and as a binary and compares. It covers a bound lambda with no type written, called with a literal and a name bound before it. It also covers a lambda that calls an agent, with its type written, which #1340 refused and #1355 permits.
- Readiness item 328 is ticked. What stays refused is refused by name, saying the type to write. Widening what the checker reads from calls is the checker's (459).

## Found

A name bound after the lambda, even before the call, does not fix the type: `loud = ...` then `word = "b"` then `loud(word)` stays unknown. That is the checker's rule today, and it is named in item 328's note for 459.

## Tested

- `cargo test -p corvid-driver --lib native_ability`: 66 passed. The old test failed on `main` before this change.
- `cargo test -p corvid-codegen-cl --test parity function_values`: 30 passed.

## Not tested

The other parity suites: this changes only tests and the readiness list.
