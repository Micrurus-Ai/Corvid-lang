# A job that runs longer than its lease is run once

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A worker claims a job for a fixed time, its lease: 60 seconds unless `--lease-ttl-ms` says otherwise. A worker now renews that claim for as long as it works on the job, so a job may run for longer than its lease and is still run once.

- `corvid jobs run` and `corvid schedule run` renew, on the interpreter and with `[jobs] run = "native"`. `corvid serve` already renewed its durable runs; it now uses the same renewal.
- `--lease-ttl-ms` now means how long a job stays claimed after its worker stops, such as a worker that was killed. It no longer limits how long a job may run.
- A worker that finds its claim gone stops that run and records nothing for the job. This happens when the worker was stopped for longer than the lease and another worker took the job, or when the job was cancelled with `corvid jobs cancel` or released with `corvid jobs drain` while it ran. The worker prints `job <id> is no longer this worker's, so its run stopped here and recorded nothing: <why>`, and the job gets a `lease_lost` audit event, shown by `corvid jobs approval audit --job <id>`.
- The `result:` line has a new count at its end, `lost=`: the runs a worker stopped this way. They are in no other count.

| Before | Now |
| --- | --- |
| `result: succeeded=N failed=N waiting=N skipped=N total=N` | `result: succeeded=N failed=N waiting=N skipped=N total=N lost=N` |

- A job's `lease_owner` was `worker-0`, `worker-1` and so on. It now ends with a tag of the worker's own process, such as `worker-0-pX3kQ9aLm2`, so two `corvid jobs run` processes on one queue never share a name.
- A concurrency limit set on a queue holds when several workers, or several processes, lease at the same moment. Before, two could each see one place free and both take it.

Both engines behave the same.

## Why

A job still running when its lease ran out was taken by the next worker that looked. The work was done twice: two model calls, two sets of effects. The first worker's result was then refused, because the job was no longer its own, and counted as a failure. A model call alone often takes longer than a lease, so this was ordinary, not rare.

## Who is affected

- A queue whose jobs run for longer than the lease. They now run once. Nothing needs changing.
- A project that raised `--lease-ttl-ms` so that long jobs would not be run twice. It can lower it again: a shorter lease now only means a killed worker's jobs are picked up sooner.
- A script that reads the `result:` line to its end, or matches `lease_owner` against `worker-0` exactly. The earlier fields keep their names and order; `lost=` is added after them.
