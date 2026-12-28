# An agent of the root file keeps its own file

Readiness 623, found with 535 (#1444).

## What was wrong

The compiled program kept the file of each imported agent twice: by the agent's id (`IrFile::agent_modules`, added for job names) and by the agent's name (`IrFile::agent_sources`). The second was the one error places, the program's own agents and native code read. A name is not an identity: when the root file and an imported module both declared an agent of one name, the root file's agent was taken for the module's. `std:ui` alone brings about two hundred agents, and a module's private agents count too, so the import line did not have to name the agent.

Seen before the fix, in a project whose `src/main.cor` and `src/counting.cor` both declare `nightly`:

- On the interpreter, an error in the root file's `nightly` was shown with no place: `error: arithmetic error: division by zero` and nothing under it. Its span was read in the module's text, which was the shorter file. With a longer module it would have named a line of the module.
- A built program left the line out: `corvid: runtime error: division by zero`, where an agent of the root file is given `, at line 7`. A prompt that could not be asked was shown as ``corvid: prompt `summarize`: ...`` with no place.
- A program whose imported module had a `main` of its own did not start: `this program has no agent of its own for `corvid run` to start with; write an agent named `main``.

## What changed

- `agent_sources` is gone. `agent_modules`, by id, is the one record, asked through `IrFile::agent_module(id)` in the new `crates/corvid-ir/src/agent_files.rs`, where `IrFile::place_of` now takes the agent's id.
- The interpreter's error carries the id of the agent it arose in (`InterpError::agent`), not its name.
- Every reader moved: the program's own agents and the agent it starts with, `render_run_error`, the constant-call check that skips a module's agents, and in native code the line of an arithmetic error and the place of a failed call (`RuntimeFuncs::agent_modules`, with `current_agent` now an id; the set `module_agents` was a second copy of the map's keys and is gone).

## The entry agent, chosen once

`corvid run` on the interpreter chose the agent to start three times: `IrFile::entry_agent`, then a lookup of that agent's name again, and in `run.rs` its own rule ("the only agent, or the first named `main`", over every agent, imported ones too) to read the command line's arguments and to print the result. All three now use the agent `entry_agent` returns. The sentence "cannot pick an entry agent to receive N CLI argument(s)" is gone with the second rule; a program with no agent to start with is told by `no_entry_agent_sentence`, as before.

## A decision

A native refusal (`NativeRefusal`, "this program does not compile to native code because...") names its agent and does not hold it: the scans in the code generator report a name. Carrying an id through them is a wider change in the native session's area. Until then `IrFile::file_of_agents_named` answers for a name: the one file its agents are in, or `Shared` when more than one file has it, and a shared name is given no place. That is the rule a type, tool or prompt declared in two files already follows: no place, never a wrong one. The refusal still says its reason and its agent.

## Tested

Linux, in WSL.

- New `corvid-cli --test a_root_agent_keeps_its_own_file_on_both_engines`: 3 passed. Each runs one project with `corvid run --target interpreter` and `--target native`. A failed prompt is shown at `src/main.cor:8:12` for the root file's `nightly` and `src/counting.cor:6:12` for the module's, in the same lines on both engines. A division by zero in the root file's `nightly` is `src/main.cor:7:13` on the interpreter and `, at line 7` in a built program. A root file's `main` starts, with and without an argument, though the module has a `main`. All 3 failed before the fix; the case with an argument was added after it and was not seen failing.
- `corvid-ir --lib`: 70 passed, 3 of them new (`tests/agent_files.rs`).
- `corvid-driver --lib`: 369 passed, with the `run_error` tests now naming agents by id.
- `corvid-vm --lib`: 349 passed, 1 ignored.
- `corvid-cli`: `a_program_with_no_main_is_told_alike` (1), `a_failed_call_is_shown_where_it_is_written_on_both_engines` (2), `a_job_runs_the_agent_its_schedule_names` (2), `a_connector_in_a_module_runs_alike_on_both_engines` (3), `a_programs_arguments_are_read_alike_on_both_engines` (1).
- `corvid-driver`: `native_run_time_errors` (4), `modules_across_files` (5), `traces_across_modules` (4), `a_scheduled_imported_agent_is_known_everywhere` (6), `constant_arithmetic` (1), `calcs_at_compile_time` (4).
- `corvid-codegen-cl`: `grounded_refusal_location` (1), `parity -- entry` (20).
- `cargo check --workspace --tests`: clean.

## Not tested

- The rest of the workspace's tests and the corpus: left to CI (`full-ci`).
- A native refusal in an agent whose name two files share: the rule is held by a unit test of `file_of_agents_named`, not by a program refused end to end.
- A module longer than the root file, where the old code named a wrong line of the module instead of no place.
- macOS and Windows.
