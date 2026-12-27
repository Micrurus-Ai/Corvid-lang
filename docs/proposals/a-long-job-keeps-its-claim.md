# A long job keeps its claim

Status: built with this proposal (2026-12-27).

## What was wrong

A worker leases a job for a fixed time, 60 seconds unless the command says
otherwise. Nothing renewed that lease while the job ran. A job still
running when its lease ran out, which is ordinary for a model call, was
leased again by the next worker that polled. The work was done twice, and
the first worker's result was refused because the job was no longer its
own.

Only `corvid serve`'s durable runs renewed, with a heartbeat of their own.

| Worker | Leases through | Renewed before |
| --- | --- | --- |
| `corvid jobs run`, interpreter | `WorkerPool` | no |
| `corvid jobs run` with `[jobs] run = "native"` | `WorkerPool`, each job in its compiled runner's process | no |
| `corvid schedule run` | `WorkerPool` | no |
| `corvid serve` durable runs | its own loop | yes, its own copy |
| `corvid jobs run-one`, `corvid jobs wait-approval` | lease and finish in one step | not needed: no work runs between |

A compiled job runner does not lease. Its worker does, so the worker's
renewal covers both engines.

## The design

**One heartbeat, owned by the holder.** `corvid_runtime::held_lease::HeldLease`
keeps a lease from the moment a worker takes a job until it lets go. It
renews every third of the lease's length, so two renewals can fail before
the lease runs out. Every worker uses it; serve's own copy is gone. It
renewed at the same rate (20 s of 60 s), so serve behaves as before.

**A busy worker cannot starve it.** The heartbeat is a thread of its own,
not a task of the worker's async runtime. A runtime whose threads are all
occupied runs no timers, and one whose blocking threads are all in use, by
the jobs themselves, runs no further blocking call; a renewal that waited
on either would lapse exactly when the worker is busiest. The first build
of this used a runtime task and did lapse that way; two tests now starve
the runtime on purpose and hold the lease.

**It cannot outlive the worker.** The heartbeat is a thread inside the
worker's process. A worker that is killed stops renewing, and the job is
leased again when the lease runs out, exactly as before this change. A
worker that drains finishes its job, then stops renewing.

**A lease can still be lost,** when the worker was stopped for longer than
the lease (a suspended machine, a paused container) and another took the
job, or when an operator cancels or drains the job. The renewal then finds
the job is not the holder's, and:

1. The work is stopped where it can be: the interpreter drops the agent's
   run at its next step; a compiled job runner's process is killed.
2. The holder records nothing: it does not complete, fail or release the
   job. The job belongs to whoever holds it now.
3. Why is kept: the job gets a `lease_lost` audit event naming the worker
   and what the job is now, and the worker's last line counts it
   (`lost=`).

A renewal that cannot reach the queue is asked again sooner. If a whole
lease passes with none confirmed, the holder treats the lease as lost: it
has run out, and another worker may hold the job.

**A lease names one holder.** Two `corvid jobs run` processes on one queue
both called their first worker `worker-0`, so one could complete a job the
other had taken. Each pool's workers now carry the pool's own random tag,
and serve leases each run under its own name, so an old holder can never
pass for the new one.

## Alternatives considered

- **A longer default lease.** Hides the bug for jobs under the new length
  and makes a dead worker's jobs wait that long. Refused.
- **Renewal inside each executor.** Three copies (interpreter, native,
  serve) of one rule. Refused: single source of truth.
- **A separate renewing thread or process.** A process could outlive its
  worker and hold a dead worker's job forever. Refused.
- **Let a holder that lost its lease finish and discard its result.** The
  work, and its effects, would still run twice to the end. Stopping it is
  stronger. Work that cannot be interrupted (a tool call already in
  flight) still finishes; its result is not recorded.

## How native code runs it

The worker is the same on both engines; it starts a compiled job runner
per job. The runner's process is started so that it dies when its worker
stops waiting for it, which is how a lost lease stops it.

## Three tiers

The backend's queue knows who holds a job; the interface reads a durable
run's state from the same row, so a run is never shown as finished by a
worker that lost it. An assistant's durable action runs through serve's
worker and keeps its claim the same way.

## Out of scope

- A compiled job runner whose worker is killed keeps running until it
  ends. It cannot record an outcome, but its calls are journaled beside
  the next holder's. Filed in the pull request.
- An index for the lease query. Leasing now reads only the jobs that can
  be leased, not every job; an index on what makes a job ready is a
  follow-up.
