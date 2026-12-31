# A retried job writes its row once

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

**A durable job that runs again no longer reads or writes your tables a second time** ([the proposal](../proposals/a-retried-job-writes-its-row-once.md)). This holds for a job run by `corvid jobs run`, a durable action run in `corvid serve`, and a built program's job.

- **Before:** a job that failed was run again from its first line, and every table operation in it ran again. A job that added a row, failed at a later step and was retried added the row twice. A `save` was made twice and its revision went up twice. An `insert`, or an `add` to a table with a `unique` rule, answered `Taken` by the job's own earlier row. A `delete` answered `Deleted`.
- **Now:** each table operation an earlier attempt finished is answered as it was then. A write is not made again, and answers the row it stored, with the same number and revision, or the conflict it was given. A read answers the rows it returned then. An operation the earlier attempt had not reached is made, and sees the table as it is now.
- **A read is answered from the record too.** A job that read a row before the step that failed sees that row again on the retry, as it was, even if the row has changed since. This is what a tool call in a job already did. A job that must see today's data reads it after the step that can fail.
- **A new table in your database.** The record of a job's writes is kept in the database the write went to, in a table named `corvid_job_writes`, written in the same transaction as the write. The table is made the first time a job writes to a database. A job whose process is killed between a write and anything after it has the row and its record, or neither.
- **A new failure.** If `corvid_job_writes` cannot be made or written (the database's role may not create a table), a job's write is not kept and the job fails with a message naming the table. Run this once with a role that may:

  ```sql
  CREATE TABLE IF NOT EXISTS "corvid_job_writes" (
      "job" TEXT NOT NULL,
      "label" TEXT NOT NULL,
      "outcome" TEXT NOT NULL,
      PRIMARY KEY ("job", "label")
  );
  ```

- A job begun on an earlier release has no record of its table operations. It resumes: the calls its journal holds are answered from it, and each table operation is made once from then on. A row it wrote before the upgrade is written again by its next attempt, as the earlier release would have.

**What to do:** nothing for a program whose jobs were written to be safe to repeat; they do the same work with fewer statements. A job that relied on a retry reading fresh data before its failing step now sees what its first attempt saw. A job that was retried in order to write again needs a new job.

## What did not change

- Outside a durable job nothing is recorded and no table is made.
- A trace of a job's run names the same table operations as before.
- A write inside a function that a prompt calls is recorded with the function's result, in the queue. A job stopped between that write and its record repeats it.
- A finished job's rows in `corvid_job_writes` are not removed yet.
- A request held for approval keeps its own record beside the held request, as before.
