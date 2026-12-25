# Replay uses the one model wiring

Readiness item 375, found with 347 (#1282).

**What was weak.** `corvid replay` (through `corvid_driver::run_replay_from_source`), `corvid test --from-traces` (`test_from_traces/promote.rs`) and `corvid trace-diff`'s counterfactual replay (`trace_diff/impact.rs`) each built their runtime's models by hand: `CORVID_MODEL`, then an Anthropic adapter if `ANTHROPIC_API_KEY` was set and an OpenAI adapter if `OPENAI_API_KEY` was. That was a second copy of `apply_model_wiring`, three times over. It lacked every other provider (Gemini, the OpenAI-compatible endpoint, a local Ollama, and the rest of the provider table), the test stand-in, and the project's recorded answers. `corvid jobs replay` wired no models at all. So a differential replay of a run that used another provider, or that answered from recordings, could not be made the way the run was made: it stopped with "no LLM adapter registered for model".

**What changed.**

- `corvid_driver::replay_runtime_builder(source_path)` (`crates/corvid-driver/src/replay.rs`) is the runtime every replay starts from: a person at the terminal answers approvals, the `.env` files `corvid run` reads are read, and the models come from `apply_model_wiring` with `load_recorded_answers(source_path)`, the two calls `corvid run` makes. A project whose `answers` line cannot be read is refused by name, as `corvid run` refuses it.
- `run_replay_from_source`, `corvid jobs replay`, `test_from_traces/promote.rs` (replay, differential and promote) and `trace_diff/impact.rs` all start from it. The three hand-written copies are deleted.
- The shadow daemon's interpreter executor (`crates/corvid-shadow-daemon/src/replay_pool/executors.rs`) carried the same copy. Its providers now come from `apply_model_wiring` too. It still registers the test stand-in first, unconditionally, and that answers every model, so as the daemon stands no call reaches a provider and no recorded answers are passed. That behaviour is not changed here; it is filed for the readiness list, since making it a choice changes what the daemon does.

**Built programs.** A built program's replay (`CORVID_REPLAY_TRACE` and its siblings in `ffi_bridge/tokio_handle.rs`) already takes `providers::with_model_wiring`, the function `apply_model_wiring` calls, with the recorded answers a built program chooses. It had no copy, and nothing native changed.

**Decided here: a replay of a recorded project answers from its recordings.** Recorded answers handle every model name, so a differential replay against a named model in a project that says `answers = "recorded"` gets the recorded answer, as `corvid run` would. To replay against a live model, start it with `CORVID_ANSWERS=live`, the same switch `corvid run` takes. The alternative, leaving recordings out of replay, would make replay the one command that ignores the project's `answers` line, which is the drift this item is about.

## Tested

- `cargo test -p corvid-driver --test replay_orchestrator`: 11 passed, among them the new `differential_replay_answers_from_the_projects_recorded_answers_as_corvid_run_does`, which records a run of a project with `answers = "recorded"` the way `corvid run` makes it and replays it differentially through `run_replay_from_source`. With `replay.rs` and `lib.rs` put back to `main`'s, it failed with "no LLM adapter registered for model `a-model-nobody-configured`"; with the change it passes.
- `cargo check -p corvid-cli -p corvid-shadow-daemon --tests`: clean, no warnings.
- `corvid-cli` replay tests: `replay_finds_its_program` 4 passed, `c3_replay_integration` 2 passed, `a_served_run_replays` 3 passed, `trace_diff` 12 passed.

## Not tested

- No test runs `corvid jobs replay`, `corvid test --from-traces` or `corvid trace-diff` with another provider or recordings; they now call the same function the new test holds.
- The shadow daemon's tests were not run here; its behaviour is unchanged by construction (the stand-in still answers first). CI runs them.
- No live provider was called.
