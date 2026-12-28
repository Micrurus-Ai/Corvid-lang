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
- **The refusal names who reads the switch.** The proposal's sentence, "only a program built for tests reads it", is false when `corvid serve` or `corvid run` says it. `MadeFor` now carries the clause: a server, a worker or a run "started for tests", and for a replay "a replay never reads it". The proposal has the amendment.

## Found

- `scripts/verify_fan_out_progress.py` starts `corvid serve` with the model stand-in. The proposal's list had it as `corvid run` only. It gains `--for-tests`.
- `CORVID_TEST_MOCK_TOOLS` that was not a JSON object replaced no tool and said nothing. It now says so on standard error.
- `scripts/both_engines.py` reads a failed run's first `corvid:` line as what it stopped for, and every program it runs has the stand-in model on, so each run's words became the start line and no longer matched `tests/both_engines/no_answer.txt`. CI's both-engines job failed on the first push. The script now leaves the start line out, held by a test in `scripts/test_both_engines.py` that failed before.
- Three example READMEs did not match what their commands do, before this change and apart from it. `local_model_chat`, `model_provider_routing` and `knowledge_base_assistant` showed their output inside quotation marks, and `corvid run` prints the text without them. `knowledge_base_assistant` left out `CORVID_MODEL`, so its `corvid run` stopped with "no model is named"; its test and CI set `mock-1`. The three pages now say what runs.
- An action that can reach an `approve` must require a signed-in caller, whom `corvid act` cannot be on this machine. So on `corvid act` the variable only ever answers an approval asked while the action runs, such as an untrusted MCP server's call. The test holds the refusal and the line, not an approved `approve`.
- Reported for filing, not filed: the three items the proposal leaves out of scope, and that `corvid run` on native code will say the line twice once a test build says its own.

## Tested

On Linux (WSL), one run each.

- **Seen failing first.** With the change to the three crates' sources reversed, `cargo test -p corvid-cli --test a_test_switch_is_honoured_only_in_a_run_made_for_tests` gave `9 failed; 1 passed; 1 ignored`: `corvid serve` started and listened with `CORVID_TEST_MOCK_LLM=1` set, the jobs worker exited 0, `corvid run` with `CORVID_APPROVE_AUTO=1` asked the terminal and was denied, a replay with it set exited 0, and no command knew `--for-tests`. The one that passed is `corvid test`, which did not change.
- **With the change.** The same file: `10 passed; 0 failed; 1 ignored`. `cargo test -p corvid-runtime --lib test_switches`: `13 passed`.
- **Tests the refusal touches**, before `main` was merged in: `serve_recorded_answers` (4), `a_jobs_trace_names_its_program` (1), `doctor` (6), `act_command` (8), `help_text_has_no_internal_names` (2), `help_is_in_groups` (2), `messages_name_no_internal_tasks` (5), `test_never_waits_for_approval` (1), `serve_durable_runs` (15), `two_servers_run_an_approved_request_once` (3), `serve_actions` (25), `examples_gallery` (6), `an_assistants_action_shows_its_cost_and_reason` (2), and the driver's `replay_orchestrator` (11) and `book_snippets_compile` (7): all passed.
- **After merging `main`** (a conflict in `run.rs`, where `main` had added `corvid run --show-engine` to the same function): `cargo check --workspace --tests` finished with no error; the new file again `10 passed; 0 failed; 1 ignored`; `corvid_run_says_its_engine_and_falls_back` (4, which runs `corvid run` on native code with the model stand-in on), `a_stopped_worker_stops_its_job` (2, the interpreter's worker and a compiled job runner, both started with `--for-tests`) and `every_ended_run_is_charged_to_its_activity` (2, `corvid serve --for-tests` and a built server) passed.
- `python3 scripts/test_both_engines.py`: 12 tests pass. The new one failed with the script's change reversed.
- The launch check's rule for `what-works-today.md` passes with the new row.
- **After the refusal was reworded to name who reads the switch**, and `main` merged in again: `test_switches` `13 passed`; the new file `10 passed; 0 failed; 1 ignored`.
- **The repository's own programs.** The book's programs, through the launch check's `check_book_examples` with the `corvid` built from this tree (`scripts/book_runs.py`, whose `corvid serve` now carries `--for-tests`): `36 programs found`, none failing. Three examples, run as their READMEs say with `corvid run` in a copy laid out as the repository is: `local_model_chat`, `model_provider_routing` and `knowledge_base_assistant` each exit 0, print what the README shows, and say the start line once with nothing else on standard error.

## Not tested

- **The both-engines test**, `a_test_switch_is_honoured_only_in_a_run_made_for_tests`, is ignored: a built program carries no mark. Its built half has never run.
- **Native code and the approval.** `corvid run --target native` with `CORVID_APPROVE_AUTO=1` was not run: that the driver refuses before a build, and that a native run with `--for-tests` approves, is read from the code, not seen. The both-engines test holds it once it is no longer ignored.
- The rest of the workspace's tests, among them the other files that gained `--for-tests` (`native_routes`, `an_assistants_cost_and_reason_are_recorded_alike_on_both_servers`, `a_job_runs_with_its_projects_settings`, `a_long_job_keeps_its_claim`, `native_jobs`), were not run here. CI runs them.
- `scripts/both_engines.py` itself was not run here; CI's both-engines job runs it.
- `scripts/verify_fan_out_progress.py`, which gained `--for-tests`, was not run: it drives a browser through Playwright, which this machine's Python does not have, and no workflow runs it. Its change is one argument to `corvid serve`.
- The two examples' `corvid build` lines, the other examples and the reference applications were not run by hand.
- No test compares the built server's template with the list: the template is slice 3.
