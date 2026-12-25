# A job's trace names its program

Readiness item 359.

## What was wrong

A durable job of a `@replayable` agent is recorded in its own trace, `target/trace/jobs/<job id>.jsonl`.

- **On the interpreter,** that trace's header named no program, so `corvid replay <trace>` asked for `--source`. A job that went wrong is the trace someone most wants to replay.
- **As a compiled job runner** (`[jobs] run = "native"`), the job wrote no trace at all, unless the program declared `traces:`. The worker gave the job's process no `CORVID_TRACE_PATH`.

## What changed

- **The interpreter.** `DefaultJobRuntimeExecutor::with_trace_source` names the program. Each job's tracer is opened with `with_tracer_naming_source`.
- **Native code.** `NativeJobExecutor::with_traces` covers each job of a `@replayable` agent. It hands the job's process three things: `CORVID_TRACE_PATH` (the same `<dir>/<job id>.jsonl`), `CORVID_TRACE_RUN_ID` (the job id) and `CORVID_TRACE_SOURCE`. The native runtime already read all three for `corvid run`.
- **One source of truth.** The worker works out the directory and the way to the program once, with `corvid_driver::source_for_trace`. It gives the same values to both executors, so the two tiers' traces name the program alike.
- **Which jobs are recorded.** It is the same on both tiers: only the jobs of `@replayable` agents, as before on the interpreter.

## Tests

- **New: `crates/corvid-cli/tests/a_jobs_trace_names_its_program.rs`.**
  - What it does: works one job on each tier. It checks that the trace exists at `target/trace/jobs/<job id>.jsonl` and that its header names `../../../src/main.cor`. Then it runs `corvid replay <trace>` from another directory, with no `--source`.
  - Before the fix: it failed, because the compiled job runner's trace did not exist.
  - After the fix: it passes.
- **Ran and passed:**
  - `corvid-vm --lib jobs` (10)
  - `native_jobs` (3)
  - `worker_tools` (6)
  - `a_job_runs_with_its_projects_settings` (8)
- **Not tested:**
  - Windows.
  - A job whose action runs on the interpreter under a native worker. That path is unchanged; it uses the interpreter executor, which now names the program too.
