# A list of numbers takes the same loop

**What.** The second slice of [a list method's loop writes into its own copy](../docs/proposals/a-list-methods-loop-writes-into-its-own-copy.md). Native `map`, `filter`, `any`, `all` and `fold` on a list of numbers with a number function now run as the loop the compiler writes for every other list. The four runtime helpers that ran them (`corvid_list_map_int`, `corvid_list_filter_int`, `corvid_list_fold_int` and `corvid_list_test_int`) are removed. So is everything that served only them:
- `native_integer_list_transform` and `native_callback_type`;
- their lowering arm and their four declarations;
- the driver's arm for them;
- `OutagePlan::runs_failing_callback`, which hoisted and tested a helper's call when its function could fail.

A list method's element type no longer chooses its path.

**Measured.** 2026-12-20, Apple M3, release build of the compiler, ten runs each, wall-clock including a few milliseconds of timer start-up. The "helpers" build is `main` before this change. Both builds give the same answers (997793 and 6000).

| Program | Helpers, typical | Loop, typical | Loop, range |
| --- | --- | --- | --- |
| 3,000 rounds of `map`, `filter` and `fold` over 100,000 numbers (the program of the earlier entries) | 0.77 s | 0.75 s | 0.74–0.75 s |
| 3,000 rounds of `any` and `all` over 100,000 numbers | 0.64 s | 0.43 s | 0.43–0.44 s |

`any` and `all` gain most: the helper called the function through a pointer for each item, where the loop has the lambda's body written in.

**Found, and fixed here.** A lambda that can fail, in a list method over text or records, was refused under `try` in native code (filed 2026-12-19). Retiring the helpers brought the same refusal to lists of numbers, which two existing parity tests caught. The cause: a lambda body that can fail is first lifted into an agent and stands as a checked call of it, a form only a lambda's own body may take. Written into the loop as it was, the check of what a `try` can catch read it as a call it cannot unwind. Now the loop takes the plain call from inside it. The expansion hoists and tests that call as it does any call, so the loop stops at the item that failed, as the interpreter does.

The helpers had needed a guard for this: they called the function for every item, so a lifted lambda first tested whether a failure was held. That guard (`lowering/expr/callback.rs`) is kept, because a function value called by name still runs through it.

**Tested.**
- `crates/corvid-codegen-cl/tests/parity/outages.rs`, each test run on the interpreter and as a built binary with the leak check:
  - new `a_lambda_that_fails_partway_through_a_list_of_text_or_records_is_caught_by_the_try_around_it`: `map` over text fails after writing one answer into its copy, `filter` over records fails after keeping one, and `fold` over text fails after it has a running value. Each is caught by its `try`, the answers agree, and nothing leaks. Without the fix in `outage_lift.rs` the build is refused;
  - `an_outage_inside_a_lambda_that_map_runs_is_caught_by_the_try_around_it` and `no_later_item_runs_after_a_lambda_failed` (one call of the failing tool in the trace, not three) now run through the loop on a list of numbers.
- All of `corvid-codegen-cl` and `corvid-driver`, `corvid-cli` `list_methods_write_into_their_own_copy`, and `cargo check --workspace --all-targets`.

**Not tested.** Linux and x86-64 were not measured.

**Still open.** The separate list of what a number lambda called by name may contain (`native_lambda_locals`) stays. It is about a function value lowered in its own function, not about list methods; its roadmap item now says so.
