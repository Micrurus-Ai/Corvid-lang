# A job that runs again writes no row twice

A durable job that fails after it wrote to a table, and runs again, no longer writes again. Each table operation its earlier attempt finished is answered as it was then:

- `Invoice.add(...)` answers the row it stored, with the same number;
- `insert`, `save` and `delete` answer the row or the conflict they answered then, and a `save` raises the revision once;
- `get`, a query and an aggregate answer the rows they returned then, so the job takes the path it took before.

A step the earlier attempt had not reached is made, and sees the table as it is now.

The record of a write is kept in the same database as the table, in a table named `corvid_job_writes`, and commits with the write. A job whose process is killed has the row and its record, or neither. The table is made the first time a job writes to a database; if the database's role may not create a table, the job's write fails and names it.

This runs on the interpreter and in a built program, and each finishes a job the other began. A job that began on an earlier release resumes: what its journal holds is answered, and each table operation is made once from then on.

Not built yet: a write inside a function that a prompt calls can still repeat if the job stops straight after it; a finished job's rows in `corvid_job_writes` are not removed; `corvid migrate plan` does not write the table.

The reference is [tables, "In a durable job"](../docs/reference/tables.md#in-a-durable-job), and [durability](../docs/book/10-agents.md#durability).
