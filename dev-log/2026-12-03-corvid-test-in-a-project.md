# 2026-12-03: `corvid test` in a new project tests it, and the starter has a test

**Found by a first-run check on current main** (a fresh folder, no keys, `corvid new notes`, then each command a newcomer tries):
- `corvid test` in the project printed "usage: `corvid test <file.cor>`" and a list of "legacy verification targets". `corvid run` and `corvid check` find the project's `src/main.cor` by themselves; `test` did not.
- Even `corvid test src/main.cor` printed "no test declarations found, 0 passed, 0 failed", because the starter had no test. A newcomer's first test run proved nothing.

**Fixed:**
- **`corvid test` with no target in a project** (a `corvid.toml` in the folder) tests the project's entry file through `resolve_project_source`, the same function `run` and `check` use. Outside a project it still prints the usage, now saying how it finds a project.
- **The starter holds a test of its AI step,** `notes_with_a_deadline_are_urgent`. It answers the prompt from the same recorded answers, so it passes with no key, the same way on every machine.
- **The quickstart's step 1** now shows `corvid test`.
- **The recorded-answers tests** bring their own `test` declarations and use a stand-in model with one canned reply, so their helper leaves the starter's test out.

**Tests:** `corvid_test_in_a_new_project_tests_its_entry_file` checks that a fresh project passes "1 passed, 0 failed" with no key, and that outside a project the command says what to pass. The first-run, recorded-answers, eval-baseline and docs-drift tests all pass.
