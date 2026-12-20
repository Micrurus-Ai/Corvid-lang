# A map's `Decimal` value grows with `+=` in native code

The native half of [a map's `Decimal` value grows with `+=`](2026-12-21-a-maps-decimal-value-grows-with-plus-equals.md), in the same pull request.

**What.** `totals["ana"] += 2.20`, and `-=` and `*=`, on a `Map<String, Decimal>` or a map of a time value, now run natively with the interpreter's digits. The map path reads the value from its slot as it does for an `Int` (`corvid_ordered_map_require_int`, which stops on a missing key), then calls the operator's runtime entry point on it through `combine_text_scalar_values`, the call a list's item takes since #1069, and stores the result with `map_set`, which releases the old value. Inside a library, a held missing key reads 0, which is no text to call with, so no call is made. The held path that leaves the map as it was now also releases the right side or the result it did not store.

**A missing key.** It stops both engines, but with different words, for an `Int` value too: the interpreter calls it a type mismatch, and native code's sentence has no "runtime error:". The test holds that both stop and name the key. The two sentences are filed together on the backend and AI roadmap.

**Tested.**

- `crates/corvid-codegen-cl/tests/parity/decimal.rs`: the checker half's program (`+=`, `-=`, `*=` with an `Int`) answers "12.00 3.30" on both engines under the leak detector, and a missing key stops both, each naming it. It mirrors the interpreter-only test in `place_assignment_e2e.rs`.
- The whole parity suite (403), `place_assignment_e2e` with `builtin_methods_e2e` (29), `native_ability` (60), `cargo check --workspace --all-targets`.

**Not tested.** The program was not run against native code before the change. That it was refused by name then is read from `native_indexed_assignment`, which took a compound operator on a map's value only for an `Int` or a `Float`. A library's held missing key on a `Decimal` value: the branch was read, not run.
