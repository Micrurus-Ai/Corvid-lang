# 2026-12-23: A built program follows its project's `answers` line

**What was wrong.** A project with `answers = "recorded"` was answered from `answers/` by `corvid run`, `corvid serve` and `corvid test`. The program `corvid build` made asked a live model unless `CORVID_RECORDED_ANSWERS_DIR` was set. The built starter board answered `500` to planning a goal; with a model and key in the environment, it would have spent money its project said not to (market-readiness item 300).

**What shipped.** [Proposal](../docs/proposals/a-built-program-follows-its-answers-line.md)
- `corvid_runtime::llm::answer_source` is the one place that decides where a run's answers come from. It reads the project's `[models]`, then `CORVID_ANSWERS` over it, and refuses an unknown value. `corvid run`, `corvid serve` and `corvid test` call it through `load_recorded_answers`; a built program calls it with the `corvid.toml` beside it (or `CORVID_CONFIG`), with the recordings in the `answers/` beside that file.
- `corvid build` places `answers/` beside every native binary of a recorded project (`build/answers_beside.rs`), replacing an earlier copy, and never touching the project's own folder when the binary is built into it.
- The built server's start line reads the same decision, so it says where answers come from as `corvid serve` does.
- `corvid build`'s note about the gap is removed.

**Decision: the carried `corvid.toml`, not an embedded declaration.** The proposal first embedded the setting in the binary, as `traces:` is. Then it turned out `corvid build` already copies `corvid.toml` beside every native binary, and the binary already reads its prices from that file. Embedding would have made a second copy of one setting. The proposal was changed before any code.

**Decision: recordings left behind are refused per question, not at start.** A program that asks no model would otherwise stop for nothing. The refusal names the file it looked in, and nothing falls through to a live model.

**Tests.**
- `a_built_program_follows_its_answers_line` runs the starter on the interpreter and as a built program. The built program is started in another folder, with a hosted model named and no key. Both give the same answer from the recordings. `CORVID_ANSWERS=live` makes both ask the model and fail alike. A copy moved without `answers/` refuses by name.
- `native_route_recorded_answers` now holds a built server started with no folder named to `corvid serve`'s answer, and checks that `CORVID_ANSWERS=live` with no model fails loudly.
- Unit tests: `answer_source` (2) and `answers_beside` (3).
- These all pass: `first_run_offline` (its build-note test is gone; the new test covers it), `serve_recorded_answers`, `unrecorded_answer_falls_back`, `recorded_answers_for_grounded_prompts`, `the_opening_example_runs_as_recorded` and `ship_plan`.

**Not done.** Libraries follow the line in a later slice, filed as readiness item 302. `the_starter_board_serves_from_both_servers` still starts the built board with `CORVID_RECORDED_ANSWERS_DIR`; it drops the variable once its pull request is on `main`.
