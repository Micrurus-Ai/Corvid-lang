# A stopped worker stops its job

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

With `[jobs] run = "native"`, `corvid jobs run` and `corvid schedule run` run each job in a process of their own. When the worker was killed while a job ran, that process used to run the job to the end. It now stops at once, with every process it started.

| The worker is killed while a job runs | before | now |
| --- | --- | --- |
| On the interpreter | the job stops with the worker | the same |
| With `run = "native"`, on Linux or macOS | the job's process runs on to the end | the job's process stops, with everything it started |
| With `run = "native"`, on Windows | the job's process runs on to the end | the job's process stops; a process it started goes on |

What the job finished before it stopped is kept in its journal. The worker that takes the job next repeats none of it.

## Why

The killed worker's claim on the job ran out while the job's process kept working, so another worker took the job and did the work again: two sets of model calls and effects.

## Who is affected

A project that runs jobs with `run = "native"` and stops workers from outside, as a deploy, a scheduler or an out-of-memory kill does. A job's work is no longer done twice when that happens. Nothing needs changing.

A job runner started by hand (`corvid build --target=jobs`) is not affected: it watches nothing unless its worker tells it to.
