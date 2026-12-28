# A program starts with its only agent

Readiness 446, found with 701. `IrFile::entry_agent` took "the only agent" from `agents`, which also holds calcs, actions' agents, the compiler's route agents and every imported module's agents. So:
- a program with one agent and one calc was refused for having "several agents and none is named `main`", with a list naming one agent;
- so was a program with one agent that imports a module of agents;
- a file whose only declaration was a calc was started with it.

## What changed

- `IrFile::own_agents` is the one filter `own_agent_names` already applied.
- `entry_agent` starts with the program's own agent named `main` (an imported module's `main` is not the program's), or else with its only own agent.
- The interpreter, native code and the build all ask `entry_agent`, so they change together.
- A `calc` named `main` still starts, because a name the author chose is honoured.
- A lone calc or action is refused, in the no-entry sentence. That changes what a program does, so it has its own release-note page: `docs/releases/next-a-program-starts-with-its-only-agent.md`.

## Tested

- `a_program_starts_with_its_only_agent_on_both_engines` runs three programs with `--target interp` and `--target native`: an agent beside a calc, an agent importing a module of agents, and a calc alone. It fails without the change, which refused the first with a list of one.
- The IR, codegen, driver and VM libs; codegen parity 497; `both_engines.py`; the corpus (only `should_fail/tier_disagree.cor` fails, as it should); `first_run_offline`, `run_entry_boundary`, the no-`main` test.

Not tested: Windows; `corvid test`, which runs a program's tests and does not pick an entry agent.
