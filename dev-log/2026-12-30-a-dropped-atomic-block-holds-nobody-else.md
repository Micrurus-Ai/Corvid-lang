# A dropped `atomic` block holds nobody else

Found while building the declared time limit for `corvid serve` (#1619), by reading the table code. It needs no time limit to happen.

## What was wrong

On Postgres, an `atomic:` block borrows a connection from the database's pool and opens a transaction on it. When the request is dropped while it waits inside the block, because its caller left, the connection went back to the pool with the transaction still open. The next request that borrowed it wrote into that transaction. Its write was answered as made, no other connection could see it, and it was lost when the connection closed.

## What changed

A block's connection is marked as not to be shared from the moment its transaction opens. A commit or a rollback that succeeds marks it as shareable again. Dropped anywhere between, the connection is closed, and Postgres rolls the transaction back.

SQLite was not affected: each block opens a connection of its own.

## Seen

On a real Postgres 16, one runtime served three rounds: a block writing many rows was dropped after 300 ms, and then another request added one row. Read afterwards from another connection, the table held none of the three added rows before this change, and exactly those three with it.

## Not seen

A browser that leaves in the middle of a block, against `corvid serve` itself. The test drops the running request as the server does when its caller leaves.
