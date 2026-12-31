# A request dropped as its transaction starts loses nothing

An automated review of #1628 found that the fix of this morning left a gap, and it was merged without an answer.

On PostgreSQL, a request whose caller left inside an `atomic:` block gave its connection back with the transaction open. The next request's writes joined that transaction and were lost with it, after its caller was told they were done. #1628 stopped a connection from being shared until its block ends, but only once `BEGIN` had been answered. A request dropped while it waited for that answer still gave the connection back, and PostgreSQL may have begun the transaction already.

## What changed

The connection is set aside before `BEGIN` is sent, and shared again only when the transaction has ended.

## The test

A request is stopped after its first wait, then after its second, and so on through forty, and after each the next request writes a row. Another program then counts the rows: every one must be there. It runs on SQLite, and on PostgreSQL where the test database is set, as it is in CI.
