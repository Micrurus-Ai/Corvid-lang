### `corvid serve` refuses to start while a declared table is missing

**Why.** The dry run of the outsider brief found it first (market readiness item 58). A table is declared in source and created by a migration. A program started before its migrations were applied listened as if all was well, and the first request that touched the table got "the request handler failed". A newcomer sees a working server and a broken page, with the cause only in the log. A team sees it in production, after the deploy reported success.

**What changed.**
- `Runtime::table_is_missing` asks a database whether it holds a table, with a query that reads no row. It is not recorded: it is no step of the program.
- `corvid_vm::table_presence` asks for each declared table and returns the missing ones and the databases that could not be asked. A database that cannot be asked is asked once.
- `corvid_driver::program_tables` lists the tables of a compiled program, its own and its imports'. `sealed_tables`, which `corvid migrate rekey` uses, now filters the same list instead of building its own.
- `corvid serve` calls these before it binds. A missing table refuses the start with each table, its database and the commands.
- The commands are worded once, `CREATE_TABLES_HINT`, for this refusal and for a failed operation.

**Decisions.**
- *A database that cannot be reached warns and does not refuse.* Nothing is known about its tables then, and many deployments start the application before the database. Requests that use it fail with the database named, as before.
- *Only existence is checked.* Comparing stored columns with the declaration needs the planner's comparison run against the live database. That is item 58a.
- *A built server is not affected.* Native code refuses table operations by name today, so there is no second place to check yet.
- All three tiers: the same refusal protects a page, a route and an assistant's action, because all three reach a table through the one runtime path that is now checked before anything listens.

**Proof.**
- `serve_missing_tables` (CLI, real `corvid serve`): with no migration applied it stops and names both tables; after `corvid migrate plan` and `corvid migrate up` it starts and answers; one table added later is named alone. Run with the check switched off, both tests fail ("started, and was still running after 20 seconds"); with it on, both pass.
- `tables_e2e`: `a_declared_table_is_found_missing_until_it_is_created` on each engine, and `a_database_that_cannot_be_opened_is_not_called_missing_tables`.
- The refusal's wording has a unit test.

**Not tested here.** The Postgres half of `tables_e2e` runs only in CI, where a test database is set. No test starts `corvid serve` against an unreachable Postgres server.

**Found while working.** The test first waited forever with the check off, because a server that starts never exits. It now gives a server 20 seconds to stop and fails if it is still running.
