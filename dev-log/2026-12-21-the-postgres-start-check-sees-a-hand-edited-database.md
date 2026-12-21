# The start check sees a hand-edited PostgreSQL database

Slice 3 of [The start check sees a hand-edited database](../docs/proposals/the-start-check-sees-a-hand-edited-database.md), and the server half of readiness item 205. SQLite was slices 1 and 2.

**What was wrong.** On PostgreSQL a server's start asked one question: is each declared table and column there? Nothing compared a stored column's type or nullability with its declaration, or looked for the indexes the program's queries need. A database whose migrations left an index out, or one changed by hand, passed the start and failed or slowed at the first query that met the difference.

**What.**

- A refactor commit that only moves code: the catalog queries `corvid migrate` asks on PostgreSQL (a table's columns, its indexes, its recorded embedding models, an older migration's column comment) and the reading of their rows now live once, in `corvid_runtime::tables::postgres_catalog`. The CLI's blocking readers call them.
- `CatalogSnapshot` reads every answer the planner's comparison can ask about the declared tables, on one connection borrowed from the program's own pool, and then answers the comparison from memory. It never runs SQL.
- `hand_edit_refusal` asks a PostgreSQL database through the snapshot, as it asks a SQLite one through `LiveSqliteHistory`, and refuses in the same words. `corvid serve` and `corvid jobs run` no longer skip the question when the program has no SQLite table. The built server and job runner already asked it of every database.

**Decided.**

- **Read first, then compare,** over an async history trait or a blocking read. The proposal gives the reasons. The comparison is unchanged, so what is refused on PostgreSQL is what `corvid migrate plan` would plan.
- **The replay question stays SQLite-only.** It needs a scratch database, which a server does not have. The live comparison covers the same ground from the database's side.
- **A database that cannot be reached is passed over,** as on SQLite. The presence check has already warned about it.

**Found and fixed.**

- **The reading list's PostgreSQL migrations lacked the `(owner, id)` index** that `latest_job` and `may_start` need. Its SQLite migrations add it in 007. The hand-written PostgreSQL migration made an index on the same columns, `extraction_owner`, but the planner knows an index by its name. The new check refused the reading list's extraction program on PostgreSQL, which is the bug 205 describes. `postgres/migrations/003_extraction_job_owner_index.sql` adds the index, as SQLite's 007 did. Nothing in CI runs `verify_reading_list_postgres.py`, which is how this went unseen; the new driver test now builds a database from those migrations on every PostgreSQL run.
- **CI's PostgreSQL job never set `CORVID_TEST_POSTGRES_SCRATCH_URL`,** so `tables_migrate`'s PostgreSQL lifecycle skipped there without failing. The job now creates the scratch database and names it, and runs the new tests.

**Filed.**

- **An index someone wrote by hand is not recognised when it has another name** (readiness 254). The planner plans its own index beside it, so the table carries both.
- **205's `corvid migrate up` and `corvid migrate status` halves** stay open: on PostgreSQL neither compares the live catalog after applying.

**Tested.** Run on this machine against PostgreSQL 14.18 with `CORVID_TEST_POSTGRES_URL` and `CORVID_TEST_POSTGRES_SCRATCH_URL` set:

- `built_server_tables::both_servers_refuse_a_postgres_database_changed_by_hand_in_the_same_words`. A desk is planned on the scratch database and applied to a schema of its own, then `Note.text` loses `NOT NULL` by hand. `corvid serve` and the built server refuse with the same sentence, which names the table and the column. With the column put back, both start and answer. Before the change, `corvid serve` started.
- `a_database_its_migrations_built_is_as_declared::the_reading_lists_postgres_migrations_build_a_database_the_start_check_accepts`. The reading list's PostgreSQL migrations build a database that `main.cor` and `extract.cor` both find as declared, and a column changed by hand afterwards is found and named. Without migration 003 the test fails, naming the missing index.
- `scripts/verify_reading_list_postgres.py` passes. Before migration 003 it failed at the extraction program's start.
- Also run and passing: corvid-cli `tables_migrate` (PostgreSQL lifecycle included), `built_server_tables`, `serve_missing_tables`, `worker_tables`, `serve_durable_runs`, `serve_recorded_answers` and `a_built_server_starts_from_any_directory`; corvid-driver `tables_e2e`; corvid-runtime `--lib tables`; `scripts/test_merge_queue_checks.py`; `cargo check --workspace --all-targets`.

**Not tested.**

- A PostgreSQL database with `tls: required` at start. The snapshot borrows from the same pool, so it uses the same connector, but no test starts one.
- A built job runner on PostgreSQL. It calls the same function as the built server, but no test runs one there.
- The new CI steps themselves run only once this is pushed.
