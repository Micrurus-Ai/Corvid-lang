# A request dropped as its transaction starts loses nothing

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**On PostgreSQL, writes could still be lost in one moment.** When a caller left at the instant its request's `atomic:` block began, its connection could go back to the others with a transaction open. The next request's writes were then answered as done and never kept. This is the rest of the fault described under "Writes on Postgres could be lost"; the first repair covered a caller who left later in the block.

**Who is affected:** programs with an `atomic:` block on PostgreSQL. SQLite is not.

**What to do:** the same as for that fault: compare what callers were told with what your tables hold.
