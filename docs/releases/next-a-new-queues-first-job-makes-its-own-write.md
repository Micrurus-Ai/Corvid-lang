# A new queue's first job makes its own write

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A durable job no longer skips its write because another queue's job had the same number.** A write was recorded under the job's number, and each queue starts at `job_1`. In a new queue beside a database that was kept, or with two queues writing to one database, a job that made the same write with the same values as the earlier job of that number was answered with the old row, and nothing was written.

**Who is affected:** programs whose durable jobs write to tables, where the queue's file was deleted or replaced, or where more than one queue uses the same database. The fault is only in nightlies, since 28 December 2026: no published version has it.

**What to do:** nothing for new jobs. If you replaced a queue's file while keeping its database, compare the jobs that finished since with the rows they should have written.
