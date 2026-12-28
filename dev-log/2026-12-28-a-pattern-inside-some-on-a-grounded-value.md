# 2026-12-28: a literal inside `Some(...)` on a grounded value builds

Readiness 728, found by Desktop with 651 (#1504): the check before a build passed a text pattern inside `Some(...)` on an `Option` of a grounded value, and code generation then refused it with "this pattern requires the interpreter". The same match on a plain `Option<String>` built.

## What changed

- `lowering/expr/match_value.rs`: a text literal is compared with a grounded text as with a plain one. A grounded text is the text itself, its sources kept against its address, so the runtime's comparison reads it unchanged. A grounded number already had its own arm.
- The same file: on a grounded `Option`, a pattern inside `Some(...)` that binds no name is matched against the plain payload. It only tests the payload, so nothing it makes needs the holder's sources.
- `result_match.rs`: `supports_match`, the one list both the check and code generation read, takes such a pattern too, so the two still agree. What it still refuses there, a name inside another pattern, gets its own words in `why_not_native`: the arm, and the line to write instead.

## Decisions

- A pattern that binds a name inside `Some(...)` on a grounded `Option`, such as `Some(Some(title))`, stays refused. Its name would need the holder's sources given to a value taken out of a nested pattern, which is the GO-1b work still open in `docs/proposals/native-grounded-option.md`. Its line there now says what is built.
- The program in Desktop's test of `corvid run`'s fallback (`corvid_run_says_its_engine_and_falls_back.rs`, #1504) was this one. No other program is known on which the check passes and code generation refuses, so the two cases that needed one are removed, as that test said to do, with Desktop's agreement. The fallback's words stay held by `run_engine`'s unit tests, and the evidence on what works today points at them.

## Tested

- `a_pattern_inside_some_on_a_grounded_value_matches_alike_on_both_engines`: a text and a number in a plain `Option` and a grounded `Option`, each matched and missed, on both engines; and the refusal words for `Some(Some(title))`. Without the change, native code refused the first test's program. 2 passed.
- `corvid-codegen-cl --lib`: 80 passed. `corvid-driver --lib native_ability`: 79 passed. The parity suite, both engines: 497 passed; `grounded_refusal_location` 1; `builtin_methods_e2e` 25 and `native_prompt_json` 29 passed.

Not run: Windows; the full workspace.
