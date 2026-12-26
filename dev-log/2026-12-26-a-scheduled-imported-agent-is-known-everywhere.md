# A scheduled agent from another file is known to every check

Market-readiness item 521, found with 477 (#1360).

## What was there

#1360 had the resolver bind a schedule's target where a call's callee is bound, and taught the served-question check and approval reachability to follow it. Other readers of a schedule still went by the written name:

- **The checker never checked a schedule's target.** A target that names nothing (`-> nightyl()`), one that names a tool or a calc, and arguments that do not fit the agent (`-> nightly("seven")` for `nightly(n: Int)`) were all accepted. The runner found out when a job fired.
- **`corvid schedule run`** named each job's task by the written name. With `import "./counting" use nightly as overnight` and `-> overnight(1)`, the job named `overnight`, which no agent of the program has, and the worker skipped every fire, silently (`skipped=2`, nothing failed). Seen before the fix with a built `corvid`. Both tiers read the task from the manifest, so a native job runner was told the same wrong name.
- **`checker/function_effects.rs`** decided whether an agent is scheduled by comparing names.
- **`corvid-abi/src/app_contract.rs`** set a contract schedule's `action` by looking the name up among the file's actions.
- **Approval reachability** still looked a same-file target up by name (`agents_by_name`).

## What changed

- **The resolver refuses a target that names nothing** (`E0301`, as any unknown name), with the nearest agent: "did you mean `nightly`?".
- **The checker checks the target as the call each run makes** (`checker/schedule_target.rs`): `ScheduleDecl::target_call()` from #1360 is checked by `check_expr`, so the callee is found by the one path every call takes (a local agent through `check_agent_call`; a `use` name through `check_imported_use_call`, which records it in `Checked::imported_calls` as every imported call is), and the arguments are checked against the agent's parameters there.
- **A target that is not an agent is `E0284`**: "a schedule runs an agent, and `send_report` is a tool" (or "a tool imported with `use`", "a calc", "a module imported whole"). The words come from `DeclKind::label`, the one copy.
- **`corvid_types::scheduled_agent`** (`scheduled_agent.rs`) reads what was bound: `ScheduledAgent::Local(def_id)` or `ScheduledAgent::Imported(&ImportedCallTarget)`, and `agent_name()`, the name the program's IR has the agent by. Every reader below asks it, never the name.
- **`corvid schedule run`** compiles with `compile_program_at_path` (keeping the checked program) and names each job's task by `scheduled_agent(...).agent_name()`. The manifest id stays the written name plus position, so a queue's existing schedules carry over.
- **The contract's `action`** is set from `scheduled_agent`: a local action. A module's actions are not served (lowering does not carry a module's actions into the program's), so a schedule of one names no action, as before.
- **`function_effects.rs`** asks whether a schedule's bound target is this agent. An agent another file can schedule must be `public` to be imported, which already limits it, so nothing changes for a program; the name comparison is gone.
- **Approval reachability** follows the binding for a same-file target too.

## Decisions

- **Check the schedule as its call, not with a schedule-only check.** The call path already resolves local and imported callees, checks arguments and records imported targets for lowering and the analyses. A second path would drift from it (this is how #1360's two checks drifted).
- **A schedule of a non-agent is refused, not run.** A job runs an agent: the interpreter's job executor and the native job runner look the task up among agents and skip anything else. A calc does nothing a job could keep; a tool or prompt is called from an agent. The hint says to write the agent.
- **The runner keeps its manifest id.** Changing it to the agent's own name would orphan every stored schedule cursor for a program that already runs.
- **Labels stay as written**: `W0902`, `E0283`, `E0747`'s "scheduled job `x`", the agent graph's `runs`, the contract's `runs`, `corvid audit` and the editor's outline say what the source says.

## Newly refused programs

A schedule whose target names nothing, names a non-agent, or whose arguments do not fit its agent. Every `schedule` in `examples/` and `tests/corpus` targets an agent of its own file with fitting literal arguments; `cargo run -p corvid-cli -- verify --corpus tests/corpus` and the example checks are left to CI (see below). Such a program never ran a job: the runner skipped or failed each fire. No stability promise covers it, but the release notes should say so: "A `schedule` whose target is not an agent of the program, or whose arguments do not fit it, is now refused when the program is checked."

## Found on the way

- The interpreter's job executor answers a job whose task names no agent with `Skip`, which `corvid schedule run` reports only as a count (`corvid-vm/src/jobs.rs`). A schedule can no longer produce one, but a job enqueued by hand still can. Filed for the list.
- A job's task is an agent's name, and lowering keeps a module's agents under their own names. A program whose root file and an imported module both declare an agent `nightly` (the root's private, the module's imported under another name) has two IR agents of one name; a job of either runs the first. Filed for the list.

## Tested

See the pull request.
