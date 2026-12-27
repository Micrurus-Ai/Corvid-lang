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
- **A busy worker cannot starve it.** The heartbeat is a thread of its own. It was first a task of the worker's runtime that renewed through the runtime's blocking threads, and that was a real weakness: with the runtime's one thread blocked, or its blocking threads all taken by jobs, no renewal ran and the lease lapsed (`a_lease_is_kept_while_its_holders_runtime_is_blocked`, `a_lease_is_kept_when_the_job_uses_the_only_blocking_thread`, both seen failing first).
- **It ends with the worker.** The heartbeat is a thread of the worker's own process. A killed or stopped worker renews no more, and the job is leased again when the lease runs out.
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

## The test that failed in CI

`a_job_longer_than_its_lease_runs_once_and_keeps_its_result` failed once in CI: the job ran twice. Two causes, both real.

- The test's lease was 300 ms, renewed every 100 ms, which leaves 200 ms for the heartbeat to run late. Beside a thousand other tests it ran later than that, and a lapsed lease is taken, as designed. On this machine under a busy loop on every core, the test as written failed 2 runs of 20 with the same message. The lease tests now use leases of seconds and wait for what they need (the job has started, both pools hold a job) and not for a fixed time.
- The heartbeat could be starved, as above. That is fixed in the heartbeat, not the tests.

After both: every lease and contention test, 20 runs in a row under the same load, 20 passed and none failed (12 tests a run, a busy loop on three times as many threads as the machine has cores).

The limit tests were timing-sensitive too, in their own way. Their six workers asked for a job with no pause, which on a loaded machine kept the holder from writing at all: one run took 197 s, long enough for a 60 s lease to run out, and another failed opening the queue. The workers now open their connections first, pause a millisecond when there is nothing to take, as an idle worker does, and hold leases longer than the test can last. The one-process form still catches the old code: put back, it held two jobs under a limit of one in 2 runs of 3. It finds the fault by chance, not every time.

## Tested

Run in WSL (Linux) on 2026-12-27.

- Seen failing first, then passing: `a_job_longer_than_its_lease_runs_once_and_keeps_its_result` (four runs of one job before), and `workers_of_one_process_leasing_together_never_exceed_a_concurrency_limit` (two jobs held under a limit of one before).
- `corvid-runtime --lib` for `worker_pool`, `held_lease` and `queue::`: 78 passed, the two starvation tests among them (seen failing against the first heartbeat). New among them: a held lease outlasts its length and ends when released; a holder is told when its lease is gone and the queue keeps why; a cancelled job is lost to its holder; a worker that lost its lease stops and records nothing; a stopped worker's job is leased again after its lease; two pools never share a worker's name; the limit holds across six connections and across six threads.
- `corvid-vm --lib jobs`: 10 passed. `corvid-runtime --test durability_corpus`: 4 passed. `corvid-driver --test job_journal --test batch_prompts`: 3 and 8 passed. `corvid-guarantees`: 28 passed, with the lease guarantee's new text and tests.
- `corvid-cli`: `a_long_job_keeps_its_claim::on_the_interpreter` passed (`corvid jobs run`, two workers, a lease of two seconds, a model call of six: asked once, one success, nothing failed); `jobs` 18, `jobs_actions` 1, `schedule_run` 5, `serve_durable_runs` 15, `c1`/`c2`/`c3` executor, trace and replay 2 each, `docs_drift_gate` 1, and the binary's `jobs` and `durable` unit tests 7.
- `cargo check --workspace --tests` finished with no error.

## Not tested

- **The other native job tests, here.** `a_long_job_keeps_its_claim::in_a_compiled_job_runner` passed on this machine on a later run, beside `on_the_interpreter`: one test, both engines. The first runs of it, and of `native_jobs`, `a_jobs_trace_names_its_program` and `a_job_runs_the_agent_its_schedule_names`, stopped at the link step because the build directory shared by several sessions held a runtime library that did not match the compiler. Those three were not run again here; the native session ran the native job tests on its machine and reported them passing, and `full-ci` runs them.
- A lost lease stopping a compiled job runner's process, and stopping a `corvid serve` durable run, have no test of their own: the signal and the pool's handling are tested in the runtime, the two call sites are not.
- A worker process killed by the operating system. The test stops the worker's task, which ends the heartbeat the same way; no test kills a `corvid jobs run` process.
- The first run of the two-connection limit test passed before the fix by chance; the one-process form is the one seen failing.
- Windows and macOS; CI runs them.
