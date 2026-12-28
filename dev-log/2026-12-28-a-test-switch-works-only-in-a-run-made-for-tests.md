# A test switch works only in a run made for tests

2026-12-28. Readiness 633, slice 2 of `docs/proposals/test-switches-work-only-in-a-test-build.md`: the decision, the interpreter's commands and the documentation. Runs on the interpreter and `corvid serve`; a built program is open, and is slice 3, the native session's.

## What was wrong

`CORVID_TEST_MOCK_LLM=1`, `CORVID_TEST_MOCK_TOOLS`, `CORVID_TEST_MOCK_INT_TOOLS` and `CORVID_APPROVE_AUTO=1` replace the model, a tool or an approval with a stand-in. `corvid serve` and the jobs worker read the first two from whatever environment they were started in and said nothing, so a deployment whose settings were copied from a CI job answered every model call from a stand-in. Nothing in the program's source said so.

## What changed

- **One function decides.** `corvid_runtime::test_switches` holds the list of switches once (name, what each does in a refusal and in the start line, the value that turns it on) and `decide(&MadeFor) -> Result<Honoured, Refusal>`. `MadeFor` says separately whether the run may honour the stand-ins and what it does with the approval: honour it, refuse it, or not read it. The module uses the standard library only, so the built server's template can be rendered from the same list.
- **The readers take the decision.** `with_model_wiring`, `RuntimeBuilder::tool_stand_ins` (which replaces `env_mock_tools_from_env`), `apply_model_wiring` and `interpreter_runtime` take a `&Honoured` and read no switch from the environment. `Honoured`'s fields are private: only `decide` makes one with a switch on, so a path that skipped the decision honours nothing.
- **Each command decides once.** `corvid serve` and the jobs worker (`corvid jobs run`, `corvid schedule run`, one function) refuse to start with a switch set unless given `--for-tests`. `corvid run` decides in the driver, after the project's `.env` files are read and before anything is compiled, built or started, so both engines refuse alike; `corvid act` decides before its action runs. Both honour the stand-ins and say the line, and honour `CORVID_APPROVE_AUTO` only with `--for-tests`. Every replay decides in `replay_runtime_builder`. `corvid test` and `corvid eval` honour the stand-ins without the line and do not read the approval.
- **`--for-tests`** is a flag on `corvid serve`, `corvid run`, `corvid act`, `corvid build`, `corvid jobs run` and `corvid schedule run`. On `corvid build` it reaches `NativeBuildOptions::for_tests` and stops there until slice 3.
- **The test helpers.** `NativeBuildOptions::for_tests()` and `corvid_test_paths::corvid_build_for_tests`, which `serve_support::built_server_of` calls. Slice 3 switches the tests that build programs over to them.
- **`corvid doctor`** names a switch that is set.

## Decisions

- **The decision comes after `.env`.** `corvid run` reads `.env` files, and a native run's child inherits what they set. A decision made in the command before the driver read them would have let a `.env` line approve everything in native code. So the driver decides, and the command hands it what the run was made for.
- **A refusal, with a third answer for `corvid test`.** The proposal's `made_for` has two permissions. `corvid test` needs a third answer for the approval, "not read": it must neither honour the variable nor refuse a test run because a developer's shell has it set.
- **The interpreter honours `CORVID_TEST_MOCK_INT_TOOLS` now.** It did not read it. `corvid run` decides before it knows the engine and its line names every switch it honours, so the line would have been false on the interpreter. The one reader of the list's text, `test_switches::fixed_numbers`, is where slice 3's two copies in `ffi_bridge` go.
- **The line is said once for a process** (`Honoured::say_line_once`), whatever number of runtimes it builds: the shadow daemon and `corvid test --from-traces` build one for each trace.
- **`as_before_for_native()`** is what `ffi_bridge` passes until the build carries a mark: every switch the environment sets, no line. It keeps a built program doing exactly what it did. Slice 3 replaces the two calls with `decide(&MadeFor::built_program(mark))` and removes it.
- **`corvid build --for-tests` does not say "built for tests" yet.** Nothing is marked, so the sentence would claim what is not built. The help text and the reference say the flag changes nothing yet.
- **Every replay is a replay.** `corvid test --from-traces`, `corvid trace-diff` and the shadow daemon's interpreter replays build their runtime in `replay_runtime_builder`, so each honours the stand-ins with the line and refuses `CORVID_APPROVE_AUTO`. The proposal's table names only `corvid replay`.

## Found

- `scripts/verify_fan_out_progress.py` starts `corvid serve` with the model stand-in. The proposal's list had it as `corvid run` only. It gains `--for-tests`.
- `CORVID_TEST_MOCK_TOOLS` that was not a JSON object replaced no tool and said nothing. It now says so on standard error.
- Reported for filing, not filed: the three items the proposal leaves out of scope, and that `corvid run` on native code will say the line twice once a test build says its own.
