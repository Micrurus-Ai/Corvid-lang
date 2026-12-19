# A built server says where its model answers come from

`corvid serve` began saying at start where model answers come from (`model_answers_line`, in `corvid-runtime`). A built server said nothing, so an operator learnt from the first request that no model was set. Readiness item 228 named both servers.

## What changed

- The route table the driver hands a built server's runner carries `asks_a_model`: whether the program has a prompt, the fact `corvid serve` reads from the same IR.
- The runner's start-line mode (`CORVID_KEPT_STATE_LINE`) prints the model line first, then the kept-state line, in `corvid serve`'s order. It reads the model and recorded answers from the variables the runtime that answers a prompt reads (`CORVID_MODEL`, `CORVID_RECORDED_ANSWERS_DIR`) and calls the one `model_answers_line`, so the two servers cannot drift.
- The server template asks the runner for its start lines whether or not it has a data directory. It used to skip the call without one; the kept-state line is still said only with a directory or `CORVID_SERVE_STATE=memory`, as before. `print_kept_state_line` is renamed `print_start_lines`.

## Decisions

- One mode for both lines, not a second runner mode: the server starts one process for its start lines, and the order is decided in one place.
- Recorded answers reach a built server only through `CORVID_RECORDED_ANSWERS_DIR`. `corvid serve` finds them from the project's `[models] answers`. The line is the same function; how each server learns the directory is not, so the recorded-answers case is held on the built server alone.

## Found on the way

Asking the runner at every start, with or without a data directory, made a slow trace collector delay the server by six seconds: every check the runner answered was exported as a run. Fixed first, in its own commit ([a built server's checks are not runs](2026-12-19-a-built-servers-checks-are-not-runs.md)), held by a test in `native_routes.rs`.

## Tested

- New `crates/corvid-cli/tests/a_built_server_says_where_model_answers_come_from.rs`, 3 tests:
  - with no model set, `corvid serve` and the built server print the same line;
  - with `CORVID_MODEL=claude-opus-5-5` and no provider key, the same line naming the missing key;
  - given `CORVID_RECORDED_ANSWERS_DIR`, the built server says it answers from them.
  The first failed before the change ("the server did not say where model answers come from") and passes after.
- Also passed: `a_built_server_can_be_told_to_keep_nothing` (2), `a_built_server_is_ready_only_when_its_stores_answer` (3), `serve_recorded_answers` (4), `native_routes`, and `corvid-driver --lib`.

## Not tested

- That a built server whose program has no prompt prints no model line: the function's unit test holds `asks_a_model = false`, but no test starts such a built server and reads the absence.
- A model whose provider needs no key: the line is the shared function's, which its unit tests hold.
