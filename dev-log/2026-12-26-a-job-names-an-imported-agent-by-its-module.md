# A job names an imported agent by its module

Readiness item 535, found with 521 (#1395). Proposal: [`docs/proposals/a-job-names-the-agent-its-schedule-runs.md`](../docs/proposals/a-job-names-the-agent-its-schedule-runs.md).

## What was wrong

When the root file and an imported module both declared `nightly`, the compiled program held two agents named `nightly`. Both job runners chose a job's agent by name and took the first one, the root file's. These ran it:

- the interpreter's executor (`corvid-vm/src/jobs.rs`, and `run_agent`, which it called by name);
- a built job runner (`corvid_job_select`).

Reproduced before the fix, on the interpreter, with `import "./counting" use nightly as overnight`, a root `nightly` and a schedule of `overnight`: `schedule registered: ... -> nightly(1 arg)`, so every fire ran the root file's agent. A job enqueued as `counting.nightly` was dead-lettered as `AgentNotDeclared`.

## What changed

- `corvid-ir/src/job_names.rs`:
  - `IrFile::job_name` gives an agent of the root file its own name, and an agent of an imported module `<module>.<agent>`. The module is spelled as its path from the program's directory, without `.cor`; a standard-library module is `std:<name>`.
  - `job_target` is the one rule that finds the agent a task names. Both engines call it.
  - The module of each imported agent is kept by the agent's id in `IrFile::agent_modules`, which no two agents share.
- The interpreter's executor resolves with `IrFile::agent_for_job` and runs the agent it found (`run_this_agent`), never by name again.
- The native runner table carries each agent's `job` name beside its own name. `corvid_job_select` matches the task over actions, unsupported agents and runnable agents with `job_target`.
- `corvid schedule run` writes the job name into the manifest. `corvid jobs enqueue`'s retries lookup uses the same rule.
- A bare name that two or more imported agents have, and the root file does not, fails as `AgentAmbiguous` and names each candidate. It never runs as a guess.
- **Fixed on the way:** `ir.root_dir` was the empty path when the source was named without a folder (`corvid schedule run --source app.cor`). No module path is found under the empty path, so the job name fell back to an absolute path. Native module models (NL-6) had the same problem. Now the empty parent is read as `.`.

## Decisions

- **Name the job's agent, not the compiled agent.** Renaming imported agents in the IR would change traces, error places, native symbols and the contract. Only the job stores the name, so the job's name is what carries the module.
- **Always qualify imported agents.** If a name were qualified only when it collides, an edit to one file would change which agent a stored job in another file runs.
- **Old jobs still run.** A stored bare name finds the root file's agent, or the one imported agent of that name. The one case an earlier release guessed at (two modules, no root agent) is now refused loudly. Schedules are upserted when the runner starts, so they take the new name at once. Their id, and so their fire history, is unchanged.

## Tested

- `corvid-cli --test a_job_runs_the_agent_its_schedule_names`: 2 passed. One run is on the interpreter and one as a built job runner (`[jobs] run = "native"`). Each has a job of `nightly`, a job of `counting.nightly` and the schedule's fires, and checks each result's fingerprint against the value its own agent returns. Before the fix, the interpreter case failed as described above; the native case was not run before the fix.
- `corvid-cli --test schedule_run`: 5 passed (its imported-name test now expects `-> counting.nightly(1 arg)`).
- `corvid-ir --lib job_names`: 5 passed.
- Other test runs are listed in the pull request.

## Not tested

- A module outside the program's directory, and a remote module. Each has a unit test for its spelling only.
- macOS and Windows.

## Found on the way

- `IrFile::agent_sources` is keyed by agent name. When the root file and a module both declare `nightly`, the root's `nightly` is taken for the module's: `own_agent_names` leaves it out, and a run error in it is placed in the module's file.
