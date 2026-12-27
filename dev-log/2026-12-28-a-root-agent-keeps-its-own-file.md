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

## A decision

A native refusal (`NativeRefusal`, "this program does not compile to native code because...") names its agent and does not hold it: the scans in the code generator report a name. Carrying an id through them is a wider change in the native session's area. Until then `IrFile::file_of_agents_named` answers for a name: the one file its agents are in, or `Shared` when more than one file has it, and a shared name is given no place. That is the rule a type, tool or prompt declared in two files already follows: no place, never a wrong one. The refusal still says its reason and its agent.

## Tested

See the pull request: this entry is written before the last run.

## Not tested

- macOS and Windows.
