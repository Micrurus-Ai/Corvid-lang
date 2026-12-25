# A shadow report says why a built program stopped

Readiness item 423. Found with 417 (#1320).

**What was weak.** When a built program stops before its run begins (a configuration it refuses, a model it cannot open), it says why on its error output and exits. The shadow daemon's native tier (`crates/corvid-shadow-daemon/src/replay_pool/executors.rs`) dropped that. With no trace file it returned only "failed to load native shadow trace ... No such file or directory". With an empty trace file (the program opened its trace and then stopped) it returned an outcome with `ok = false`. The daemon never reads that outcome's `error`, so the alerts were worked out from an empty trace. Either way, the person reading the report was sent looking in the wrong place.

**What changed.**

- New `ShadowExecutorError::ProgramStopped { status, said, cut }`. The native tier returns it when the program fails and its trace is missing or holds no `RunStarted`. The daemon reports it as it reports a failed interpreter run, which is also an error (`ShadowExecutorError::Runtime`): an error alert whose message reads "the built program stopped before its run began (exit status 1), so there is no shadow trace to compare. It said: ...". No variant already there fit. `Runtime` holds a typed runtime error, which a separate process cannot hand back, and `TraceLoad` is the wrong reason.
- What the program said is the end of its error output (its standard output when the error output is empty). Only the last 16,000 characters are kept (`PROGRAM_OUTPUT_KEPT`), and the report says so when the start was cut. A failed run that did write a trace keeps its `error` the same way. Before, it kept the whole output, unbounded and unredacted.
- Secrets: a program's error output can quote a key it was given. Every value of an environment variable named `*_KEY`, `*_TOKEN`, `*_SECRET` or `*_PASSWORD` is replaced, as a trace replaces it (`RedactionSet::from_env`, the set the built program's own tracer uses). This happens before the cut, so a cut cannot leave part of a secret behind. The built program sees only the daemon's environment plus the project's answers folder, model and `corvid.toml` path, so this set covers every secret it could have been given.
- One implementation: the code that keeps the end of a stopped program's output (`corvid_runtime::stopped_program_output`) and the code that names how it ended (`exit_status_text`) are new in `crates/corvid-runtime/src/stopped_program.rs`. They are lifted from `corvid-cli`'s native job executor, which had its own copy (`last_of`). That executor now calls them, so a native job's failure is redacted too. That is the same weakness in a second place.

**Decided here.** An error, not an outcome. An outcome from a run that never began has nothing to compare, and the daemon would raise dimension and invariant alerts from an empty trace. The interpreter tier already reports a failed run as an error, so the two tiers now match.

**Three tiers.** Backend: an operator running the shadow daemon on built programs sees the program's own reason, such as a missing connector mode or a model it cannot open. AI: a model-backed program that stops because its model or key is missing names the model, not a missing trace. Interface: nothing here.

**Found and filed (unnumbered, in the pull request).** The interpreter tier's shadow runtime traces with an empty redaction set (`RedactionSet::empty()` in `build_runtime`), and its error alert quotes the runtime error unredacted. A recording made by `corvid run` redacts from the environment. The two should redact alike.

## Tested

- New `crates/corvid-shadow-daemon/tests/native_replay_program_stopped.rs`. A program declares a connector, and a run that never calls it is recorded natively with `CORVID_CONNECTOR_MODE=replay`. It is then replayed through `NativeShadowExecutor` without a mode, so the binary stops before its run begins with "this program calls connectors, so it needs a mode". The test expects `ProgramStopped` with exit status 1 and that message. With the executor change taken out (the new error type kept so the test compiles), it failed: the executor returned an outcome with `ok=false` whose error, the program's message, nothing reads. With the change it passes.
- `stopped_program` unit tests in `corvid-runtime` (4): output kept whole, its end kept with `cut` when long, exactly the kept length not cut, a secret replaced before the cut.
- `cargo test -p corvid-shadow-daemon`: every test target passed (15 targets, including `native_replay_pool` and the new test). The doctest step failed to start because another session's build had removed shared library files from the build directory (`can't find crate for corvid_runtime`). The crate has no doctests that this change touches.
- `cargo check -p corvid-cli`: no errors or warnings.

## Not tested

- The missing-trace-file case (a model that cannot be opened stops the binary before it opens its trace) was not reproduced. `prepare_built_program` now places models before every start (#1320), and I found no other way to make a built program stop before its tracer opens. It takes the same branch as the empty trace: a failed run whose trace cannot be read.
- The `corvid-cli` native job tests were not run here. `last_of` keeps the same end of the output, now redacted. CI runs them.
- The daemon binary (`corvid-shadow`) was not started by hand, and the alert log line was not read. The alert's message is the error's text, which the test reads.
