# A list's `Decimal` or time item grows with `+=` in native code

`prices[0] += tip`, on a list whose items are `Decimal`, `Duration` or `Instant`, now builds and runs natively with the interpreter's answer, through a list of lists too. Before, native code took a compound operator on a list's item only for `Int` and `Float`, and refused the program by name.

**How.** Not the rewrite a field takes (`bill.amount = bill.amount + tip`): written out, `prices[i()] = prices[i()] + tip` would run the index twice. The indexed path already evaluates each index once, then the right side, then reads the slot, so it calls the operator's runtime entry point on what it read (`combine_text_scalar_values`): the operation is chosen from the same tables `a + b` uses, `DecimalOperation::for_binary` and `time_methods::time_binary`, with an `Int` widened exactly first. The slot's text is borrowed for the call, and the store releases it.

Inside a library, an index past the end is held and the statement writes to a zeroed stand-in slot. There is no text there to call with, so the call is skipped on that path, and what the stand-in was given is released as before (nothing, for an `Int` right side).

A map's value is unchanged: the checker refuses `+=` on a map's `Decimal` value in every program ("a compound operator valid for `Decimal`"), so there is nothing to run. That is the front end's, and is filed.

**Tested.**

- `crates/corvid-codegen-cl/tests/parity/decimal.rs`: `+=` and `*=` with an `Int` on a list's `Decimal` items; `+=` and `-=` on a list of lists, one reading another item; an index past the end stopping both engines with one sentence. Under the leak detector. Seen refused by name before.
- `crates/corvid-codegen-cl/tests/parity/time.rs`: `*=` with an `Int`, and `+=`, on `Duration` and `Instant` items.
- The whole parity suite (402), `native_run_time_errors`, `cdylib_catalog`.

**Not tested.** The library's held index past the end on a `Decimal` item: no library test reaches it, and the branch was read, not run.
