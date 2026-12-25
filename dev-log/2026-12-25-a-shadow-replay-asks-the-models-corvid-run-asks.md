# A shadow replay asks the models `corvid run` asks

Readiness item 413, filed and done by this change. Found with 375 (#1313).

**What was weak.** The shadow daemon's interpreter executor (`crates/corvid-shadow-daemon/src/replay_pool/executors.rs`) registered the test stand-in, `EnvVarMockAdapter`, first and unconditionally. That adapter answers every model name, and the first adapter that handles a model wins, so every model call in a shadow replay was answered by the stand-in. A differential shadow replay against a real model was silently a replay against the stand-in, and a project's recorded answers were never passed. The native executor started the cached binary without the project's recorded answers or its `corvid.toml`, so a project that answers from recordings had no model to ask there.

**What changed.**

- The interpreter executor builds its runtime from `corvid_driver::replay_runtime_builder(source_path)`, the one every replay command uses: the `.env` files `corvid run` reads, and `apply_model_wiring` with the project's recorded answers. The stand-in is registered there only when `CORVID_TEST_MOCK_LLM=1` asks for it, as for `corvid run`. The daemon keeps approving its own runs, since it has no person at a terminal; it sets that approver over the builder's.
- The native executor starts the binary with the variables `corvid run` gives a built program: the recorded answers folder, the model named for unrecorded questions, and `CORVID_CONFIG`. Those lines were inline in `run_via_native_tier`; they are now `corvid_driver::project_env_for_built_program`, which both call, so the two cannot drift.
- Both executors refuse to start when the project's `answers` line cannot be read, with the line's own message (`[models] answers = "sometimes"` is not a source; write `"recorded"` ... or `"live"` ...). New error variant `ShadowExecutorError::ModelAnswers`.

**Decided here.** In a recorded project, a differential shadow replay against a named model gets the recorded answer, as `corvid replay` does since #1313 and as `corvid run` does. `CORVID_ANSWERS=live` in the daemon's environment makes it ask live models. Keeping the stand-in on by default was not an option under "no hidden defaults": which model answers a shadow replay is a cost and correctness choice, and the stand-in answered it without the author choosing.

**Three tiers.** Backend: the daemon's replays now agree with every other replay command. AI: a differential replay compares against the model it names, which is the whole point of the check. Interface: nothing here.

**Found and filed (unnumbered).** The native executor does not place the program's local models beside the cached binary, which `corvid run` does with `place_models_beside` before every native run; a program that imports a local model may not find it in a native shadow replay.

## Tested

- New `crates/corvid-shadow-daemon/tests/shadow_replay_model_answers.rs`: `a_differential_shadow_replay_is_answered_by_the_projects_recorded_answers` records a run of a project with `answers = "recorded"` the way `corvid run` makes it, changes the recording, and replays it differentially through `InterpreterShadowExecutor`; the shadow output is the changed recorded answer. `a_shadow_daemon_whose_answers_line_cannot_be_read_does_not_start` holds the refusal and its wording. With the source changes taken back out, both failed: the first with "unusable reply: prompt `decide_refund`: expected Bool, found a string" (the stand-in's empty answer), the second because the daemon started. With the change, both pass.
- New `native_differential_shadow_replay_is_answered_by_the_projects_recorded_answers` in `tests/native_replay_pool.rs` holds the same on the native tier. An earlier form of it, which recorded with the stand-in, failed before the change with "no LLM adapter registered for model `a-model-nobody-configured`". The final form calls `project_env_for_built_program`, which does not exist before the change, so it was not run against the old code. With the change it passes.
- `cargo test -p corvid-shadow-daemon`: every test target passes. No existing daemon test relied on the stand-in being always on, so none needed `CORVID_TEST_MOCK_LLM=1` added.

## Not tested

- `corvid run`'s native path now takes its answers and `corvid.toml` variables from `project_env_for_built_program`. The lines moved unchanged; the `corvid-cli` tests that hold them (`a_built_program_follows_its_answers_line` and others) were not run here. CI runs them.
- No live provider was called; a differential shadow replay against a real model is held only through recorded answers.
- The daemon binary (`corvid-shadow`) was not started by hand.
