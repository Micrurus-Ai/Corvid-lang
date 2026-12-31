# A new queue's first job makes its own write

An automated review of #1512 found that a job could skip its write without a word. It was merged without an answer.

A durable job records each table write in the program's own database, so that a job that runs again does not write twice. The record was found by the job's number alone, and every queue numbers its jobs from `job_1`. After a queue's file was made again beside a database that was kept, or where two queues write to one database, a new `job_1` that made the same write with the same values found the old job's record. It was answered with the old row, and nothing was written.

## What changed

- A queue has an identity of its own, random and kept in its file. A record is under the identity and the job's number.
- A queue written by an earlier release gains its identity when it is opened, and keeps how many jobs it had numbered by then. Those jobs also look under their number alone, so one that wrote before the upgrade does not write again after it.

## What is left

Records an earlier release wrote stay under the number alone. In a queue from before the upgrade, a job of that time could still find the record of an even older queue, as it could before. A job made after the upgrade cannot.

## Tested

The tests of this change run on SQLite, and on PostgreSQL where the test database is set: two queues whose first jobs write the same row, and a job recorded by an earlier release that runs again. What ran and its results are in the pull request.
