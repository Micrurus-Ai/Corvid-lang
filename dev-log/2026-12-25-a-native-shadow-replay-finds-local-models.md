# A native shadow replay finds the program's local models

Readiness item 417, filed and done by this change. Found while building 413 (#1316).

**What was weak.** A built program opens each model it imports beside its own binary. `corvid run` places those models beside the cached binary (`place_models_beside`) before every native run, because the build cache is shared and what was placed for one run need not be there for the next. The shadow daemon's native tier (`crates/corvid-shadow-daemon/src/replay_pool/executors.rs`) started the same cached binary without placing them, so a native shadow replay of a program that imports a local model could not find it.

**What changed.**

- New `corvid_driver::prepare_built_program(source_path, ir, binary)`: it places the program's models beside the binary and returns the variables the binary is started with (recorded answers, the model for unrecorded questions, `CORVID_CONFIG`). Both `corvid run`'s native tier and the daemon's native tier call it, and nothing else, before every start. #1316 shared the variables; this shares the whole preparation, so a third step added later reaches both.
- `project_env_for_built_program` is now private to the driver; its only callers went through `prepare_built_program`.
- Errors are typed: `PrepareBuiltProgramError::Models` (a model could not be placed, or changed after the check) and `::Answers` (the `answers` line cannot be read). The daemon maps them to `ShadowExecutorError::Io` and `::ModelAnswers`; `corvid run` prints the message as before.
- `corvid-shadow-daemon` gets a `local-models` feature that turns on `corvid-driver/local-models`, so its tests can replay a program with a local model. CI's local-models job runs the new test.

**Decided here.** One function covering placement and variables, not a second call of `place_models_beside` in the daemon: two call sites of two steps is the drift #1316 already had to undo once.

**Found and filed (unnumbered).** When the built program stops before writing its trace, the native executor returns a trace-load error ("failed to load native shadow trace ... No such file or directory") and drops the program's own stderr, so the real reason (here, a missing model) never reaches the daemon's report. It should return a failed outcome carrying the program's stderr, as it does when the program writes a trace and exits non-zero.

**Three tiers.** Backend: a shadow replay of a program that uses a local model runs it as `corvid run` does. AI: local models are now checked by the native shadow daemon, not only hosted ones. Interface: nothing here.

## Tested

- New `crates/corvid-shadow-daemon/tests/native_replay_local_models.rs`: a program imports a small tokenizer (`corvid_models::testing::WORD_TOKENIZER`) and returns `tok.count("hello corvid world")`. The cached binary is recorded the way `corvid run` starts it, the placed `models/` folder beside the binary is then removed, and the trace is replayed through `NativeShadowExecutor`. With the daemon's change taken out (the executor calling only the old variables function), it failed: the binary stopped before writing a trace, and the executor returned "failed to load native shadow trace ... No such file or directory". With the change it passes, and the tokenizer is beside the binary again.
- `cargo test -p corvid-shadow-daemon --features local-models --test native_replay_local_models --test native_replay_pool --test shadow_replay_model_answers`: 1, 2 and 2 passed.
- `cargo check -p corvid-shadow-daemon -p corvid-cli --tests` without the feature: compiles with no errors.

## Not tested

- `corvid run`'s native path now calls `prepare_built_program` in place of the two calls it had; the behaviour is the same. The `corvid-cli` tests that hold it were not run here; CI runs them.
- The daemon binary (`corvid-shadow`) was not started by hand.
- Only a tokenizer was used; ONNX, embedding and language models go through the same placement code but were not replayed here.
