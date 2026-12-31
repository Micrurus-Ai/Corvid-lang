# A stopped worker stops its job

2026-12-28. Readiness 716. Runs on the interpreter and in native code, held by one test that runs both.

## What was wrong

With `[jobs] run = "native"`, each job runs in the program's compiled job runner, a process the worker starts. When `corvid jobs run` was killed (`SIGKILL`, a crash, an out-of-memory kill), the runner was not told and ran its job to the end. Meanwhile the worker's lease ran out and another worker took the job, so the work was done twice. Since #1483 the runner leads its own process group, so a closed terminal's hang-up did not reach it either. On the interpreter the job runs inside the worker and ends with it.

## What changed

- **The worker holds the runner's input open.** `output_until` (`crates/corvid-cli/src/native_jobs.rs`) starts the runner with a piped standard input and `CORVID_JOB_WORKER_HOLDS_INPUT=1`. It takes the input before waiting, because waiting for the output would close it, and holds it, never written, until the wait ends. However the worker ends, the operating system closes it.
- **The runner stops when it closes.** When a runner bound to a durable job is told the worker holds its input, a thread reads the input to its end (`ffi_bridge/durable_job.rs`, `stop_when_the_worker_goes`). It then kills the runner's process group on Unix, which is the runner and everything it started, since the worker made it a group leader. A runner that leads no group is killed alone. On Windows the runner ends itself, and a process it started goes on: that is 718, already filed.
- **Nothing is recorded.** No worker is left to read an outcome. The job's journal keeps the steps that finished, so the worker that takes the job next repeats none of them.
- The setting's name is the runtime's constant (`corvid_runtime::ffi_bridge::WORKER_HOLDS_INPUT_ENV`), read by the worker from there.

## Decisions

- **A pipe, not a signal or a poll of the parent.** A pipe's closing is the one signal every platform gives at the moment a process ends, however it ends, and it needs nothing the worker must remember to send. Watching the parent's process ID would poll, and on Unix the ID of a dead parent's orphan changes to the system's first process, which is a guess, not a signal.
- **Only when the worker says so.** A runner run by hand keeps its terminal as its input, and closing that must not kill it. So the runner watches its input only under the setting.
- **Kill, not a clean end.** The runner may be in the middle of a model or tool call. A clean end would run the runtime's shutdown, which waits for tools and sends the trace. The job is about to be another worker's, so the runner stops as a lost lease stops it (#1483).

## Tested

On macOS, one run each:

- `cargo test -p corvid-cli --test a_stopped_worker_stops_its_job`: 2 passed, one test per engine. Each starts `corvid jobs run` on a job that asks the model twice, three seconds each, kills the worker with `SIGKILL` once the first question is logged, waits six seconds, and counts the questions: 1 on both.
- **Before and after.** With the change stashed and the CLI rebuilt, the compiled runner's test failed with 2 questions: the runner asked the second after its worker was dead. With the change, 1.
- The other jobs tests, run together, 10 files and 49 tests, all passed: `native_jobs`, `a_long_job_keeps_its_claim` (both engines), `jobs`, `jobs_actions`, `worker_tools`, `worker_tables`, `a_job_runs_with_its_projects_settings`, `a_job_runs_the_agent_its_schedule_names`, `a_jobs_trace_names_its_program`, `schedule_run`. The worker's unit tests in `native_jobs.rs`, including `a_lost_lease_stops_every_process_the_job_runner_started`: 2 passed.

## Not tested

- Windows. The runner ends itself there by the same input; no Windows machine ran it here. CI runs the test only on Unix, since it kills with `kill -KILL`.
- A worker stopped with `SIGTERM` or by a closed terminal. They end the worker the same way `SIGKILL` does as far as the pipe is concerned, but only `SIGKILL` is tested.
- `scripts/both_engines.py` and the full workspace.
