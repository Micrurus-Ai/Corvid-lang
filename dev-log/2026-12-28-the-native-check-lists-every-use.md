# 2026-12-28: the native check lists every use, not only the first

Readiness item 730, found by Desktop with 651.

**What changed.** Three scans in code generation returned the first use they met: grounded numbers, grounded `Option`s, and names bound again with another type.
- Each now returns every use: `unsupported_grounded_number_uses`, `unsupported_grounded_option_uses` and `retyped_locals::refusals`. The single-use functions stay as the first of each list, for the build that stops there.
- The driver loops over each list. In its list-everything mode (`corvid check --native`) every use is listed. In its stop-at-the-first mode (`corvid run`, `corvid build`) the first refuses, as before.

**What was weak, and is stronger.**
- The two grounded scans each carried a copy of one block walk. There is now one, `grounded_use::uses_in_agent`. It leaves out a use written inside or around one already listed, so an expression is named once and not again for each expression it holds.
- The scans see a function written in place twice: where it is written, and as the agent the code generator lifts it into (`__corvid_main_arm_…`). Stopping at the first hid this. Listing every use showed each such function twice, once under its internal name. `grounded_use::without_lifted_repeats` leaves out a lifted agent's use when a use in the agent that wrote it covers the same place. A lifted agent's use that nothing covers is still listed.
- The retyped-locals pass used to stop the whole program at its first refusal. It now goes on past each one: a local refused inside a loop is known by its new type from there, so it is not refused again.

**Three tiers.** This is a compiler check, so it touches the backend tier only. A coding assistant that reads `corvid check --native` now gets the whole list in one call.

**Tested.**
- New: `every_use_of_a_grounded_number_native_code_cannot_build_is_listed_once` in `crates/corvid-driver/tests/native_code_lists_what_it_cannot_run.rs`. It fails on `main`'s code, which listed one use, and passes now.
- Passed: codegen lib (82), parity (499), `grounded_refusal_location` (1), driver lib (378), `native_prompt_json` (29), and the CLI's `build_names_the_line_of_a_grounded_use` (1), `a_pattern_inside_some_on_a_grounded_value_matches_alike_on_both_engines` (2) and `corvid_run_says_its_engine_and_falls_back` (2).

**Not tested.**
- Retyped locals have no test that lists two of them. The type checker refuses the shapes the pass refuses (E0271), so no program that type-checks reaches it today.
- The grounded `Option` list has no test with several uses. It runs through the same walk as the grounded-number list, which is tested.
