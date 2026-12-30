# Writes after an abandoned request on Postgres are kept

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed: writes on Postgres that were answered as made, and lost

**Under `corvid serve`, a write to a Postgres table could be lost after its caller was told it was made.** All of these had to hold:

- the program keeps its tables on Postgres;
- it is served by `corvid serve`;
- a request was abandoned (its caller closed the page or lost the connection) while it was inside an `atomic:` block.

The abandoned block left its transaction open on a shared connection. A later request that was given that connection wrote into the open transaction. Its caller was answered as usual, but the write was never committed: no other connection saw it, and it was gone once the connection closed.

In a test on a real Postgres server, three later requests each wrote one row after an abandoned block. All three were answered as made, and none was in the database. Now all three are kept, and what the abandoned blocks wrote is undone.

**Which versions:** the code is in 0.2.0 and every later release we checked, up to 0.2.7-beta.2.

**Not affected:** a program on SQLite, where each block has a connection of its own, and a built server, where each request has a process of its own.

**What to do:** move to this release. If you run `corvid serve` on Postgres with `atomic:` blocks, compare what your callers were told with what the tables hold. The activity history lists the actions that were answered as done. Restarting an older server closes its connections, which ends the fault until the next abandoned block.
