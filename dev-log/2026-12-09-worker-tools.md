### A worker loads the program's tools (worker tools WT-1)

**Why.** Planning the native-jobs widening found that no worker loaded host tools, on either tier. `corvid serve` autoloads a project's `tools.py` and takes `--with-tools-cdylib`. `job_worker`, which `corvid jobs run` and `corvid schedule run` share, did neither, so every job that called one of the program's own tools failed at the call with "no handler registered". The jobs guide's own example calls `gmail_recent` and `gmail_send`. The [proposal](../docs/proposals/worker-tools.md) covers this (WT-1) and the native runner's half (WT-2, WT-3).

**What changed.**

- **One shared loader.**
  - Refactor commit: the cdylib loader moved unchanged from `serve_cmd.rs` to `host_tools.rs`.
  - `host_tools(file, ir, cdylib, command)` loads `tools.py` and the library, for `corvid serve` and the workers alike. Its messages name the command.
- **Worker tools.** `worker_tools` adds a stand-in for each declared tool that nothing implements. The stand-in fails naming the tool, the command and the flag: "start `corvid jobs run` with `--with-tools-cdylib <library>` whose `__corvid_tool_x` implements it, or implement it in `tools.py`".
  - A runtime-implemented tool is dispatched before the registry is read, so a stand-in never hides one.
  - A connector operation is left to the runtime's own message.
  - The stand-in fails with a non-outage error, as `UnknownTool` does, so `try` does not swallow a missing deployment.
- **The flag.** `corvid jobs run` and `corvid schedule run` take `--with-tools-cdylib`, and `job_worker` passes it on.
- **Test support.** The fixture cdylib's build helper moved to a shared test module, used by both the serve and worker tests.

**Design.** The same flag and the same loader as `corvid serve`, so a tool works alike on every surface; this is "one obvious way". A `corvid.toml` declaration was considered and left for later. It would replace the flag on all three commands at once, never sit beside it. Desktop owns the schedule runner and agreed to this change touching its CLI and `job_worker`'s signature. It asked for a test on each command and a loud failure naming the tool and the flag on both, and has both.

**Three tiers.** Backend: background jobs can call the project's Rust and Python tools. AI: an assistant's action that enqueues tool-calling work completes instead of failing at the first tool. Frontend: nothing changes; a page reads the job's status.

**Proof.** `crates/corvid-cli/tests/worker_tools.rs`:
- a job calls the fixture library's `echo_string` and its result carries the tool's answer;
- a scheduled job does the same;
- without the flag, the job fails naming the tool and the flag, on `corvid jobs run` and on `corvid schedule run`;
- a tool the library lacks is named at start.

`serve_smoke` passes unchanged (34 tests).

### The compiled job runner loads the same library (worker tools WT-2)

**What changed.**

- **Codegen.**
  - Every native tool call already goes through the runtime's registry (`corvid_runtime_call`). A binary only adds a link-time reference to each `#[tool]` entry point, so the linker pulls in the staticlib.
  - The job runner leaves those references out (`tools_at_run_time`), as a library target does.
  - Which tools a host implements is now one function, `corvid_codegen_cl::host_tools::is_host_tool`: not a runtime tool, not a connector operation. Native lowering's `runtime_call_ops` and the worker's refusal both use it.
- **Runtime.**
  - With `CORVID_TOOLS_CDYLIB` set, `build_corvid_runtime` opens the library and keeps it open.
  - A tool with no registered implementation is looked up there by `tool_entry_symbol(name)` (`__corvid_tool_<name>`) on its first call, in `host_tool_registered` and `corvid_invoke_tool`.
  - The CLI loader names the symbol through the same function.
- **Driver.** A job runner is checked as if its tools are supplied, and refuses `--with-tools-lib`.
- **Worker.**
  - `NativeJobExecutor` hands each job's process the canonical library path and clears any inherited one.
  - `job_worker` refuses `[jobs] run = "native"` for a program with host tools and no `--with-tools-cdylib`, naming the tools and the flag.

**Design.** One artifact for both tiers: the cdylib a worker loads for the interpreter is the one its compiled jobs open. A staticlib per tier would make switching `[jobs] run` change which flag is needed. Lookup happens on first call, so the runner needs no list of names, and the worker already names at start any declared tool the library lacks.

**Proof.** In `worker_tools.rs`:
- `a_tool_using_job_has_the_same_outcome_on_both_tiers`: the fixture's `fixture_upper`, which only the library implements, answers on each tier, and the result fingerprints are equal. With the hand-off of `CORVID_TOOLS_CDYLIB` removed, the native half fails.
- `native_jobs_of_a_tool_using_program_need_the_library`.
- `a_tool_the_library_lacks_fails_its_native_job_by_name`.

The fixture gained `fixture_upper` because the test runtime archive links its own `echo_string`, which would have answered without the library.

### A program with a `Caller` action gets a job runner (worker tools WT-3)

**What changed.**

- **What the runner leaves out.** `corvid_codegen_cl::job_runner_program` leaves out every agent that takes a `Caller`, and, to a fixed point, every agent that reaches one by a call or a function reference. Native code cannot check an action's `requires`, but the runner never runs an action's body. Before, such a program could not build a runner at all.
  - The driver runs the native ability scan on the runner's program.
  - Codegen builds the runner's table from the whole program first, then lowers what is left.
- **Identical refusals.**
  - A job naming an action's body is refused as `ActionNotRunAsAgent`, as before.
  - A job naming a plain agent that takes a `Caller` gets the interpreter's exact outcome. Its arguments before the `Caller` decode in order. Then `corvid_job_argument_without_form` refuses the `Caller` argument with `corvid_public_json::no_json_form`, the decoder's own wording, now shared.
  - An agent left out only because it reaches one is `NativeUnsupported`.

**Found while building it.** A forged `Caller` in a job's payload for a plain agent was the risk to rule out: a payload must never supply the caller an action checks. The interpreter already refuses it, because a `Caller` has no JSON form. The runner now refuses it in the same words, and the test pins both.

**Proof.**
- `a_program_with_a_caller_action_builds_a_runner_for_its_other_agents`: a plain agent, an action's body with a forged caller, and a `Caller` agent with an object and with a string all give identical outcomes on both tiers.
- `a_program_with_a_caller_action_runs_natively_and_keeps_its_action_path`: through `corvid jobs run`, the plain job runs natively and the action job runs through the action path.
