# A job names the agent its schedule runs

Readiness item 535. Status: built.

## The problem

A durable job names the agent it runs by a text name, its task, which the queue stores. A module's agents keep their own names in the compiled program, so when the root file and an imported module both declare `nightly`, the program holds two agents named `nightly`. Both engines picked the first agent of that name: the interpreter's job executor (`corvid-vm/src/jobs.rs`) and a built job runner (`corvid_job_select`). A schedule of the imported one wrote the task `nightly`, and every fire ran the root file's agent, with no error. A job could not name the imported agent at all.

```corvid
# app.cor
import "./counting" use nightly as overnight

agent nightly(label: String) -> String:
    return "root " + label

schedule "0 2 * * *" zone "UTC" -> overnight("tick"):
    missed: run once
    retries: 0
```

Before this change each fire ran `app.cor`'s `nightly`, not `counting.cor`'s.

## The decision

**An imported agent's job name includes its module.** A job of an agent of the root file is named by the agent's name, as today: `nightly`. A job of an agent of an imported module is named `<module>.<agent>`, where `<module>` is the module's path from the program's directory, with `/` between folders and without `.cor`: `counting.nightly`, `lib/counting.nightly`. A standard-library module is `std:<name>` (`std:ui.button`); a module outside the program's directory is its path from there, with `..` (`../shared/counting.nightly`). It is the spelling a reader already knows from `import "./counting" as counting` and `counting.nightly(...)`.

The schedule's manifest, the stored job, `corvid jobs list` and `corvid schedule run`'s `schedule registered:` line all show that name. A trace still names the agent by its own name, as before: the trace is a record of the run, and its format does not change.

**One rule finds the agent a task names**, `corvid_ir::job_target`, which the interpreter's executor and the built job runner both call, over the same list of job names (`IrFile::job_name`):

1. A task that is an agent's job name runs that agent.
2. A bare name that no root-file agent has runs the one imported agent of that name.
3. A bare name two or more imported agents have, and the root file does not, is refused, naming each: `` `nightly` is an agent of more than one module (`counting.nightly`, `reports.nightly`); enqueue the job by one of those names ``. The job fails (`AgentAmbiguous`), so it is not run as the wrong agent.
4. Anything else is a task the program does not declare, as before (#1407).

## Data written by an earlier release

`docs/stability.md`: stored data written by an earlier release is read by every later one. A job an earlier release stored for an imported agent carries the bare name. Rules 1 and 2 run it as it ran before wherever that release ran the right agent: a root-file agent keeps its bare name, and a bare name of a single imported agent still finds it. Only where the earlier release ran the first of two agents of one name does the stored job now get a loud answer instead of a guess: the root file's agent (rule 1, which is what the earlier release ran), or the ambiguity refusal (rule 3). A schedule's manifest is upserted each time `corvid schedule run` starts, so its task takes the new name at once; its id, and so its fire history, does not change.

## Alternatives considered

- **Rename imported agents in the compiled program.** The item's own wording. Every reader of an agent's name (traces, error places, `corvid run`, native symbols, the contract) would change with it, and a trace's format with it. The job is what stores the name, so the job's name is what carries the module; the compiled program still knows each agent by its own name plus its module (`IrFile::agent_modules`).
- **Qualify only when two agents share a name.** Then adding an agent to one file would change the stored name of a job in another, and a stored job would run something else after an unrelated edit.
- **The alias the root file imports under** (`overnight`). An alias belongs to one importing file; the same module imported twice under two names would give one agent two job names, and a job enqueued by hand would have to know which file's alias to use.
- **The DefId.** Not stable across compiles: any edit renumbers it.

## Out of scope

- `IrFile::agent_sources` is keyed by name too, so the root file's `nightly` is taken for the module's when a run error's place is shown. Filed for the list.
