# A worker's tools, on both tiers

**Status:** proposed 2026-12-09 by the Mac session. No grammar change. Follows [native durable jobs](native-durable-jobs.md) ND-3, which filed "Native jobs everywhere a worker runs".

## The problem

A program that calls its own tools cannot run as a durable job, on either tier.

- **The interpreter's worker registers no host tools.** `corvid serve` autoloads a project's `tools.py` and loads a Rust tools library given with `--with-tools-cdylib`. It registers each `__corvid_tool_<name>` it finds and names the ones it does not. `job_worker`, which `corvid jobs run` and `corvid schedule run` share, does neither. A job that calls a tool fails at the call with "no handler registered for tool". The same program works under `corvid serve`.
- **The native job runner has no way to link them.** A native binary links a tools staticlib given with `corvid build --with-tools-lib`. `job_worker` builds the runner with none, so `native_ability` refuses a tool-using program, and `[jobs] run = "native"` stops the worker at start.
- **A program with an action that takes a `Caller` cannot build a runner at all.** `compile_to_object` refuses the whole program, because native code cannot check an action's `requires`. Yet the runner never runs an action's body; actions keep their path on the interpreter.

The fourth gap ND-3 filed, `corvid serve`'s durable runs, is not a worker gap. Every durable run there is an action's run. Running an action's body natively is the proposal's stated non-scope, waiting on native action support. The roadmap item is corrected to say so.

## The design, in a realistic program

```corvid
tool lookup_order(id: String) -> Order dangerous
tool notify(customer: String, text: String) -> Nothing

prompt classify(order: Order) -> Category:
    with batch
    "Classify this order's complaint: {order.note}"

agent triage(id: String) -> Category:
    order = lookup_order(id)
    category = classify(order)
    notify(order.customer, "We are looking into it: " + category.to_string())
    return category
```

```sh
cargo build -p shop-tools --release      # crate-type = ["cdylib"]
corvid jobs run --source src/main.cor --state jobs.sqlite \
    --with-tools-cdylib target/release/libshop_tools.dylib
```

The same command runs `triage` on either tier, as `[jobs] run` says.

- **One flag, as `corvid serve` takes it.** `corvid jobs run` and `corvid schedule run` take `--with-tools-cdylib`, the flag `corvid serve` already has, with the same meaning and messages. A project's `tools.py` is autoloaded as `corvid serve` autoloads it. One function, `host_tools(file, ir, cdylib)`, does both for all three commands. Today that code lives only in `serve_cmd.rs`.
- **One artifact for both tiers.** The native runner calls tools through the runtime's tool registry, the path a library build already takes (`tools_via_registry`), not through linked `__corvid_tool_<name>` symbols. The worker passes the library to each job's process (`CORVID_TOOLS_CDYLIB`). The runner's runtime opens it and registers the program's tools at start, by the same `host_tools` rules, before it reads its job. The developer builds one cdylib and names it once, whichever tier the project chose. A tool the library lacks is named when the worker starts, on both tiers, never at the call.
- **Actions left out of the runner.** The job runner is compiled without the bodies of actions whose `Caller` native code cannot check. An agent that calls such an action is refused per agent (`NativeUnsupported`, naming the action), as ND-2 refuses an agent whose types have no native form. Every other agent runs natively.

## Alternatives considered

- **Link a staticlib into the runner (`--with-tools-lib`).** This is the native binary's way. The developer would then build and name two artifacts from one crate, one per tier, and switching `[jobs] run` would change which flag is needed. Two ways to say one thing fails "one obvious way".
- **Declare the library in `corvid.toml` (`[tools] cdylib = ...`).** It would be declared once for every command. But `corvid serve` already takes the flag, so a second spelling would follow, and a deployed worker's library path is the operator's choice, like `--state`, not the program's. If a project-level declaration is wanted later, it replaces the flag on all three commands at once.
- **Run tool calls of a native job in the worker over IPC.** This keeps the runner tool-free, but every tool call would cross a process boundary, and a crashed tool would take down the worker that ND-3 isolated from crashes.

## Across the tiers

- **Backend:** a project's own Rust and Python tools run in background jobs, interpreted or compiled, with the journal, waits and approvals jobs have.
- **Frontend:** nothing changes. A page reads a job's status and result from the queue.
- **AI:** an assistant's actions that enqueue work which calls the project's tools now complete instead of failing at the first tool call. A dangerous tool in a job still waits for approval, as on every surface.

## Slices

- [x] WT-1. Done 2026-12-09. `host_tools` shared by `corvid serve` and `job_worker`. `corvid jobs run` and `corvid schedule run` take `--with-tools-cdylib` and autoload `tools.py`. Tests:
  - a job calling a Rust tool from the cdylib succeeds on the interpreter;
  - a missing tool is named when the worker starts;
  - `corvid serve`'s behavior is unchanged.
- [x] WT-2. The native runner calls tools through the registry and opens `CORVID_TOOLS_CDYLIB` at start. `[jobs] run = "native"` accepts a tool-using program when the library is given, and refuses it, naming the flag, when it is not. Done 2026-12-09:
  - The runner never links the program's tools (`tools_at_run_time`). Its runtime opens the library and looks up a tool's `__corvid_tool_<name>` there on its first call. `corvid build --target=jobs --with-tools-lib` is refused.
  - Which tools a host implements is one rule, `corvid_codegen_cl::host_tools::is_host_tool`. Native lowering and the worker's refusal both use it.

  Tests:
  - the same tool-using job gives the same outcome on both tiers;
  - native jobs of a tool-using program need the library;
  - a tool the library lacks fails its native job by name.

  A tool's reported failure is not tested here: the fixture library cannot report one, since its `corvid_tool_failed` is its own copy of the runtime. Both tiers read it through one `call_registered_host_tool`, whose own tests cover it.
- [x] WT-3. The job runner leaves out the bodies of actions that take a `Caller`. An agent calling one is `NativeUnsupported`. Done 2026-12-09:
  - `job_runner_program` leaves out every agent that takes a `Caller`, and every agent that reaches one by a call or a reference. The driver's native ability scan and codegen both use it.
  - A job naming an action's body is refused as on the interpreter (`ActionNotRunAsAgent`).
  - A job naming a plain agent that takes a `Caller` is refused as the interpreter refuses it. The arguments before the `Caller` decode in order, then the `Caller` argument is refused with the public decoder's own words (`no_json_form`), so the outcome is identical. No job can supply a `Caller` on either tier.
  - An agent left out only because it reaches one is `NativeUnsupported`.

  Tests:
  - `a_program_with_a_caller_action_builds_a_runner_for_its_other_agents`: four payloads give identical outcomes on both tiers;
  - `a_program_with_a_caller_action_runs_natively_and_keeps_its_action_path`: through `corvid jobs run`.

## Not in scope

- Running an action's body natively, including `corvid serve`'s durable runs. This follows native action support.
- Tools from a TypeScript or other non-Rust host in a native job. `tools.py` tools run natively only if the native runtime can host Python; otherwise a native job that calls one is refused by name at start.
