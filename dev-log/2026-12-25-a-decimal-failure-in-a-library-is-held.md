# A `Decimal` failure in a library is handed to its host

Readiness item 355.

## What was wrong

In a library built with `corvid build`, an operation that can fail is "held": its failure unwinds to the host as `CORVID_CALL_RUNTIME_ERROR`, and the host keeps running.

`OutagePlan::traps` decides which operations are held. Its arm for `+ - * / %` and negation answered only whether the result is an `Int`. That arm came before the one for `Decimal` and the time types, so a `Decimal` operation was never held by itself.

The existing library test still passed, because its `Decimal` division was followed by `.round_half_even`, and that method is held. A bare `Decimal` operation was not: a remainder by zero, or a product past 38 digits, aborted the host's process ("thread local panicked on drop").

## What changed

The `Int` arm is now a guard. Only an `Int` answer is decided there; a `Decimal` or time answer goes on to the arm that holds it.

## Tests

- **New: `a_bare_decimal_operation_that_fails_inside_a_library_returns_a_runtime_error`,** in `crates/corvid-runtime/tests/cdylib_catalog.rs`.
  - What it does: makes a remainder by zero and a product past 38 digits fail inside a library call. It checks that each is a runtime error and that the next call works.
  - Before the fix: the test process aborted (SIGABRT).
  - After the fix: it passes.
- **Ran and passed:**
  - `cdylib_catalog` (32)
  - `corvid-codegen-cl --lib` (77)
  - `parity decimal` (29)
  - `outage_expansion` (4)
- **Not tested:** Windows and Linux. CI runs this file there.

The interpreter already refuses both operations with the same runtime error, so nothing changed on that side.
