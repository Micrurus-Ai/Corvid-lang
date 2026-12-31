# A library holds a failed step on an item

## What it is

Two review findings, one cause: a library tells its runtime that a failure will be tested (`corvid_runtime_may_hold`) around each operation the outage expansion hoisted, and the runtime then holds the failure for the test to unwind the call. Two operations ran without it, so the runtime's failure ended the host process:

- **A compound step on a list's item or a map's value of `Decimal` or a time type.** `combine_text_scalar_values` calls the runtime's Decimal or time operation; the indexed assignment is tested after it, but holding was never turned on around that call, and the map's lookup turns it off just before. Each of the four call sites now goes through `combine_held`, which turns holding on around the call when the statement is tested.
- **Arithmetic whose answer is `Grounded<Float>` or `Grounded<Int>`.** The outage plan judged an operator by its exact type, so a grounded answer was never hoisted or tested; the grounded operator lowers the plain operator underneath, whose finite-answer check then trapped. The plan now judges the number a grounded value holds, through `grounded_number::ungrounded`, the same function the grounded operator's lowering uses.

## After review

The first version gave the plan its own copy of the projection from a grounded type to its number. The review pointed at `ungrounded`, which lowering already had; it is now `pub` in the crate's `grounded_number` module and both call it, so the plan and lowering cannot disagree on what a grounded operator runs.

## Found on the way

The checker refuses `totals["ben"] *= factor` with `factor: Int` on a map of `Decimal`, where `x *= factor` on a `Decimal` name is accepted: the map's compound assignment does not reuse the Decimal operand rule. That is the checker's, in the other session's area; told it. The test writes `.to_decimal()` for now.

## Tested

On macOS: the new `a_failed_step_on_an_item_is_the_calls_error_not_the_hosts_end`, which ended the test process before each fix (one part for each); the interpreter's refusal of each failing call in the same test; the Decimal and time parity tests (60); the grounded and Float parity tests (44); `struct_prompt_return` (12); `outage_expansion` (4); `corvid-codegen-cl`'s library tests (88).

## Not tested

- A failed step on an `Instant` or `ZonedTime` item; they take the same call as a `Duration`.
- Linux and Windows, until the pull request's run.
