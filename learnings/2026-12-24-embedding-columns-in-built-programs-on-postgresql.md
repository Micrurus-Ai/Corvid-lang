# A built program's embedding columns work on PostgreSQL

A built program stores, reads and searches `Embedding<m>` columns on PostgreSQL (pgvector) exactly as on SQLite, and exactly as `corvid run` and `corvid serve` do. The stored vector, a `nearest` ranking's order and its scores are the same on both engines and on both the interpreter and the built binary. A database either one wrote is read by the other.

A key declared `numbered` still works only on SQLite. On PostgreSQL it is refused by name when the program is checked.
