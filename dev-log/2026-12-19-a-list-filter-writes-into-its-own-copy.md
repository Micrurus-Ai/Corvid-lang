# A list `filter` writes into its own copy

**What.** Follows [a list `map` writes into its own copy](2026-12-19-a-list-map-writes-into-its-own-copy.md). Native `filter` with a function value now copies the list once, walks the copy with a `for` that takes no snapshot of its own, and moves each kept item forward over it. At the end it cuts the copy to what it kept. One list is made, never grown.

**How.**
- New `BuiltinMethodKind::ListTruncate`, which no program can name. Only `list_transform_loop` writes it. Native code lowers it to a new runtime call, `corvid_list_truncate(list, length, typeinfo)` in `lists.c`, which releases each slot past the cut once. Each slot owns one reference: a kept item moved forward was given its own by the loop's item, and the slot it came from keeps the one it had.
- The driver's check of what native code runs (`native_ability.rs`) accepts it beside `slice`.
- Both in-place loops now stay off a list that holds grounded numbers. On such a list native code runs only `append`, `first`, `last` and `length`, so it keeps the loops that build a new list, which give the same answer.

**Measured.** 2026-12-19, Apple M3, release build, the program of the `map` entry (3,000 rounds of `map`, `filter` and `fold` over 100,000 numbers). The loop was forced on integer lists by a switch that is not committed. All builds give 997793. Ten runs each, wall-clock:

| Build | Fastest | Slowest | Typical |
| --- | --- | --- | --- |
| Loop as it was | 0.91 s | 1.05 s | 0.93 s |
| Integer helpers | 0.74 s | 0.77 s | 0.74 s |
| `map` in its copy | 0.72 s | 0.73 s | 0.73 s |
| `map` and `filter` in their copies | 0.71 s | 0.72 s | 0.71 s |

The loop is now at or a little under the helpers. Retiring the helpers for integer lists is the proposal's second slice and comes on its own.

**Found.** The first forced build was refused by `corvid build` ("program calls `list_truncate` ... which native code does not run yet"). The parity tests call the code generator directly, so they never ran the driver's own check. The new CLI test runs both engines through `corvid run`, so that check is covered. It failed without the `native_ability` arm and passes with it.

**Tested.**
- `crates/corvid-codegen-cl/tests/parity/function_values.rs`, each test run on the interpreter and as a built binary with the leak check:
  - `filter_leaves_the_list_it_filters_as_it_was_and_releases_what_it_drops` (some, none and all of the items kept, a filter of a filter, and a second name for the list): with the release in `corvid_list_truncate` removed, it fails with 5 values left unreleased;
  - `filter_keeps_records_in_their_order`.
- `crates/corvid-cli/tests/list_methods_write_into_their_own_copy.rs`: `map` and `filter` on text and records, through `corvid run` on both engines, with the allocation count.
- The helper that runs a program on both engines moved from `check_validates_imports.rs` to `tests/both_targets/mod.rs` (a pure move), so the new test calls the same one; `check_validates_imports` passes, 22 tests.
- The whole parity suite, the `corvid-codegen-cl` library tests, `corvid-driver`'s `calc_rules_native` and `builtin_methods_e2e`, and `cargo check --workspace --all-targets`.

**Not tested.**
- Whether `map` on a list of grounded numbers was refused by #1054 before this guard: no test program here makes one.
- Linux and x86-64 timings.
