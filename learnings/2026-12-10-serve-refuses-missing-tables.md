# 2026-12-10: `corvid serve` refuses to start while a table is missing

A table is created by a migration. If you start a program before applying its migrations, `corvid serve` now stops before it listens and says which tables are missing:

```text
error: `corvid serve` did not start: table `Ticket` of database `desk` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

With several, each is listed with its database. Before this, the server started and the first request that touched the table failed.

What to know:

- Every table the program declares is checked, including those of imported modules.
- A database that cannot be reached at start is a warning, not a refusal. Requests that use it fail, with the database named, until it can be reached.
- Only existence is checked. A table whose columns are behind the declaration is still found by the first operation that uses it (market readiness item 58a).
- `corvid run` is unchanged: an operation on a missing table fails with the same commands named.

See [tables](../docs/reference/tables.md#migrations).
