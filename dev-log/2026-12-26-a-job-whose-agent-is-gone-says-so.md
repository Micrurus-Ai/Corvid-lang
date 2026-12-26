# A job whose agent is gone says so

Market-readiness item 533, found with 521 (#1395).

## What was there

A durable job names its agent by name. When no agent or action of the program has that name, the interpreter's job executor (`crates/corvid-vm/src/jobs.rs`) answered `JobOutcome::Skip`, and so does a compiled job runner (`ffi_bridge/job_runner_exports.rs`, `corvid_job_select`). The worker pool (`crates/corvid-runtime/src/worker_pool.rs`) then:

- counted it as `skipped` in the `result:` line, and said nothing else;
- left the job leased, without writing anything to its record. When the lease ran out (60 seconds by default), the next poll took the job again and skipped it again, for as long as the worker ran. The job's record never said why.

The comment said this let "per-task pools coexist on one queue". No command starts such a pool: `corvid jobs run` and `corvid schedule run` each run one program against its queue, and a skip did not even hand the job back, it held it for a lease's length.

#1395 stopped a schedule from making such a job. A job can still have one: added by hand (`corvid jobs enqueue --task nightly`), or stored by an older version of the program, which has since renamed or removed `nightly`.

## What changed

- **Such a job fails at once, for good.** The pool answers `Skip` with `DurableQueueRuntime::dead_letter_leased`: the job is dead-lettered on its first attempt, whatever retries it has left, with failure kind `AgentNotDeclared` and the reason `job_arguments::task_not_declared` writes: "the program declares no agent or action named `nightly`, so job `job_1` cannot run and is not tried again; restore `nightly` and requeue the job with `corvid jobs retry --job job_1`, or cancel it with `corvid jobs cancel --job job_1`".
- **The worker says it while it runs.** `WorkerPool::with_dead_letter_report` tells a callback of each job the pool dead-letters, this one and any job whose retries ran out. `corvid jobs run` and `corvid schedule run` print `job <id> failed and will not run again (<kind>): <reason>` for each, as it happens.
- **It counts as failed.** The `result:` line's third count was `skipped`; with nothing skipped any more, it counted only runs released to wait for a provider's batch. It is now `waiting=`. Release note: `docs/releases/next-a-job-whose-agent-is-gone-says-so.md`.
- `leases.rs`: `fail_leased_with` and `dead_letter_leased` share one private `finish_failed`, so a dead-lettered job's record is written one way.

## Decisions

- **Dead-letter, not retry and not hold.** Waiting cannot make an agent appear; only a change to the program can. Retrying would spend every attempt on the same refusal, and holding the job (a new status) would add a state no command lists. A dead-lettered job is already what `corvid jobs dlq` lists, `corvid jobs retry` requeues and `corvid jobs cancel` cancels, so the reason can name those commands and they work as written.
- **The refusal is made in the pool, from the `Skip` both engines answer.** The interpreter's executor and a compiled job runner both answer `Skip` for an undeclared task, and both run under the same `WorkerPool` (a native worker's `NativeJobExecutor` reads the runner's recorded outcome and hands it to the pool). Turning `Skip` into the failure there gives both engines the same record, the same words and the same printed line from one place, without changing what either executor answers. `native_job_runner.rs`'s parity case ("a task the program does not declare" is `skip` on both) still holds. The words live in `corvid_runtime::job_arguments`, beside every other job refusal both engines share.
- **The reason names the commands with their default queue.** The pool does not know the path the worker was given; a worker started with `--state` adds the same flag to `retry` and `cancel`.
- **Every dead-lettered job is printed, not only this one.** A job whose retries ran out was also only a count before. The line carries the failure kind and the fingerprint the record already holds, which `corvid jobs dlq` shows too.
- **`Skip` keeps its name.** Renaming the variant would touch `ffi_bridge/job_runner_exports.rs`, the native session's file; its documentation now says what it means: the task names no agent of the program.

## What native must do

Nothing for the behaviour: a built runner records `skip`, and the worker dead-letters the job as it does for the interpreter. Optional, for the native session: rename `JobOutcome::Skip` to say what it means (the JSON tag `skip` must stay, since a runner built by an older `corvid` writes it), and update `corvid_job_select`'s comment, which still says the task "is skipped".

## Tested

See the pull request: `corvid-runtime` `worker_pool` unit tests (a new one: a job answered `Skip` is tried once, dead-lettered with the reason, told to the report once, with a 1 ms lease and three retries left), `corvid-vm` `jobs` tests, and `corvid-cli` `c1_executor_integration` (the job runs through the real executor and pool), `jobs` (a new end-to-end case through the built `corvid`: the printed line, `failed=1`, `corvid jobs inspect` shows the record, a second run does not touch it), `c2_trace_integration` and `schedule_run`.

## Not tested

- The native worker path end to end (`[jobs] run = "native"` with a job for a missing agent): it goes through the same pool, but no test runs it, and native tests do not run on this machine. `native_jobs.rs`'s `waiting=0` assertion was updated by hand and not run here.
- A job dead-lettered with a stored job from a real older program: the test adds the job by hand, which is the same row.
