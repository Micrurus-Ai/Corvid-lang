# A lost lease stops a Windows job runner and what it started

Status: built 2026-12-28. Readiness item 718.

## What is wrong

When a worker loses a job's lease, the job is another worker's, and this worker's run of it must stop (`native_jobs::output_until`). On Unix the job's runner leads its own process group, and the whole group is killed: the runner, and any tool or Python host it started. Windows has no process groups. There, only the runner was killed, and what it started went on with work that is now another worker's.

## The design

On Windows each runner runs in a job object of its own, and a lost lease stops the job (`TerminateJobObject`). Every process the runner starts is in the job, because a process started inside a job joins it.

The order is what makes it hold:

1. The runner is started suspended (`CREATE_SUSPENDED`), so it runs no code.
2. It is put in a new job (`AssignProcessToJobObject`).
3. Its one thread is resumed (found by a thread snapshot of the process, `CreateToolhelp32Snapshot`).

No process the runner starts can begin before step 2. A runner that cannot be put in a job is not run: it is still suspended, and dropping it kills it. The worker reports the job as failed with the reason, as for a runner that cannot start. That refuses; it never degrades to the old behaviour.

The code is `crates/corvid-cli/src/job_object.rs`, used by `native_jobs.rs` on Windows only.

### Why not the alternatives

- **Assign the runner to a job just after it starts, without suspending it.** For the moment between its start and the assignment, a process the runner starts would be outside the job. The runtime starts nothing that early today, but this would rest on timing, not on the order.
- **Kill on close (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).** That also stops what a run left behind when it ends on its own, or when the worker itself ends. On Unix the group is killed only on a lost lease. One rule on both systems: the job is stopped only on a lost lease.
- **Start the runner with the job given at creation (`PROC_THREAD_ATTRIBUTE_JOB_LIST`).** The standard library's process builder cannot pass an attribute list on stable Rust.

## Tested

The unit test that holds the Unix half (`a_lost_lease_stops_every_process_the_job_runner_started`) has a Windows twin in the same file: a runner that starts `ping` and waits for it, a lost lease, and the check that `ping` has ended. A second test holds that a runner started suspended still runs to its end and gives its output and exit code. CI's Windows job runs both (`cargo test -p corvid-cli --bin corvid native_jobs`).

## The three tiers

Nothing for the interface or an assistant: a job's record and what anyone sees of it are unchanged. Windows workers now stop the same work Unix workers stop.
