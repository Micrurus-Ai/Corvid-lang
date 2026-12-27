# A job that runs longer than its lease is run once

## What was wrong

A worker leased a job for 60 seconds and never renewed the lease. A job still running when it ran out, which is ordinary for a model call, was leased again by the next worker that polled. The work was done twice, and the first worker's result was refused because the job was no longer its own. Found by an architecture review.

Reproduced before any fix: a pool of two workers, a lease of 300 ms and a job of 1.5 s ran the job four times in 2.2 s (`a_job_longer_than_its_lease_runs_once_and_keeps_its_result`).

## Every worker that leases

| Worker | Renewed before | Now |
| --- | --- | --- |
| `corvid jobs run`, interpreter (`WorkerPool`) | no | yes |
| `corvid jobs run` with `[jobs] run = "native"` (`WorkerPool`; each job in its compiled runner's process) | no | yes |
| `corvid schedule run` (`WorkerPool`) | no | yes |
| `corvid serve` durable runs | yes, a copy of its own | yes, the shared one |
| `corvid jobs run-one`, `corvid jobs wait-approval` | not needed: they lease and finish in one step | unchanged |

A compiled job runner does not lease; its worker does. No built program leases jobs.

## What changed

The design and its alternatives are in [the proposal](../docs/proposals/a-long-job-keeps-its-claim.md).

- **One renewal.** `corvid_runtime::held_lease::HeldLease` keeps a lease from the moment a worker takes a job until it lets go, renewing every third of the lease's length. The worker pool and serve's durable runs both use it; serve's own heartbeat is gone. Serve renewed every 20 s of a 60 s lease, which is the same rate.
- **It ends with the worker.** The heartbeat is a task of the worker's own process. A killed or stopped worker renews no more, and the job is leased again when the lease runs out.
- **A lost lease stops the work.** When a renewal finds the job is not the holder's (the worker was stopped for longer than the lease, or the job was cancelled or drained), the run is told through the lease's signal, which the worker binds to the run's `Runtime` (`with_job_lease`). The interpreter's executor drops the agent's run; the native executor kills the job runner's process; serve drops the run. The holder records nothing for the job, the queue keeps a `lease_lost` audit event saying what the job is now, and the worker prints a line and counts the run in `lost=`.
- **A renewal that cannot reach the queue** is asked again sooner. Once a whole lease has passed with none confirmed, the holder treats the lease as lost.
- **A lease names one holder.** Two `corvid jobs run` processes on one queue both had a `worker-0`, so one could complete a job the other had taken. A pool's workers now carry the pool's own random tag (`worker-0-<tag>`), and serve takes each lease under its own name, so a run that lost its lease can never pass for the one that holds it now.
- **Leasing is one transaction** (its own commit). Counting the leases a concurrency limit allows and taking the lease were separate statements, so two workers could both count "one place free" and both take it. They are now one `BEGIN IMMEDIATE` transaction. The transaction also reads only the jobs that can be leased, not every job in the queue with its payload, and an idle poll takes no write lock.

## Found on the way

- The lease guarantee's own text said "extending a lease for a long-running step is not built yet". It is now, and the registry and `core-semantics.md` say so, with the new tests.
- Serve's busy-run guard removed whatever entry a run's name had when it ended. A run that lost its lease would have removed the entry of the run that replaced it, so a cancel would not have found it. It now removes only its own.
- Serve's heartbeat stopped for good on one failed renewal, such as a busy database. The shared one asks again.

## Filed, not fixed here

- A compiled job runner whose worker is killed keeps running to its end. It cannot record an outcome, but it journals its calls beside the next holder's. Stronger: the runner ends when its worker does.
- Leasing reads the ready jobs in creation order with no index that serves it. Stronger: an index on what makes a job ready, measured on a queue of a million finished jobs.
- `dead_lettered()` and other reads still load every job to filter in memory.

## Tested

TESTED_PLACEHOLDER

## Not tested

NOT_TESTED_PLACEHOLDER
