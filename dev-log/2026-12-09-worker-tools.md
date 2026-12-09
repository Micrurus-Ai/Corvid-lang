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
