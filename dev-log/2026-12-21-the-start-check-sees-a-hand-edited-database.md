# The start check sees a hand-edited database

Readiness item 58b, slices 1 and 2 of [The start check sees a hand-edited database](../docs/proposals/the-start-check-sees-a-hand-edited-database.md). SQLite. PostgreSQL is slice 3, with item 205.

**What was wrong.** A server's start asked two questions: is each declared table and column in the database, and do the migration files hold every declared change? A column whose type or nullability was changed by hand after the migrations ran passed both, and so did a dropped index. The difference showed up at the first query that met it.

**What.**

- Two refactor commits that only move code:
  - `compare` is now `replay`, then `stored_differences` with `Rehearse::Yes`.
  - `SqliteHistory`'s catalog reads are now functions over a `&Connection` (`sqlite_stored_columns`, `sqlite_stored_indexes`, `sqlite_recorded_models`).
- `LiveSqliteHistory` is a `MigrationHistory` over the connection the program itself uses, lent by the registry (`DbRegistry::connection`) with any encryption key applied. Its `run` refuses and never executes SQL.
- `corvid_runtime::tables::hand_edit_refusal` runs `stored_differences(.., Rehearse::No)` on each SQLite database. The start check asks it third, after the presence check and the migrations check:
  - In `start_tables::refusal`, for the built server and the built job runner.
  - In `missing_tables::refuse_missing_tables`, for `corvid serve` and `corvid jobs run`.
  - It reads the runtime's `DeclaredTable`s through `corvid_driver::declared_tables`, the mapping the build already used, now public, rather than a third copy.
- The planner's refusals now have structure: `PlanRefusal { difference, fix }`, shown whole as before, so `corvid migrate plan` prints the same text. The start check names only the difference, because the planner's fix ("add a new column, fill it…") is not the fix for a hand edit. `difference_lines` is shared by both checks, and the `Refused` enum chooses which wording.

**Decided.**

- **Third, not instead.** The new check runs only when the first two pass. A missing table, or a change the migrations do not hold yet, is explained by those refusals, and their fix is the one to follow.
- **A database that cannot be reached is passed over,** as the presence check passes it over with a warning, so the new check never turns that warning into a refusal.
- **Never refusing a database the migrations built.** This comes from Desktop's review. The comparison is the planner's normalised one. A database built by its migrations has the same catalog as the in-memory replay the second question already checks, so the new check can only refuse where the live database differs from that replay. A test holds it.

**Tested.**

- `built_server_tables::both_servers_refuse_a_database_changed_by_hand_in_the_same_words`: a migrated database has `Note` rebuilt by hand with `text` stored as `INTEGER`. `corvid serve` and the built server refuse with the same sentence, which names the table and the column. With the table put back, both start and answer. With the check turned off, the test fails, because the server starts.
- `a_database_its_migrations_built_is_as_declared`: every example whose program declares SQLite tables and keeps its migrations (at least three) builds a fresh database from them, and the check finds it as declared. Hand-written migrations in three forms (lowercase types; `VARCHAR`, `INT` and a key without `NOT NULL`; `INT` and `BIGINT` keys) are held to the same rule: wherever the replay holds the declaration, the live database does too.
- Also run and passing: corvid-cli `built_server_tables`, `serve_missing_tables`, `worker_tables`, `migrate`, `tables_migrate`, `migrate_in_a_project`, `migrate_rekey`, `a_key_the_table_numbers`, `migrate_trusts_the_database` and `migrate_says_what_it_did`; corvid-driver `native_job_runner_tables` and `tables_e2e`; the corvid-runtime library tests; the binary's migrate unit tests.

**Not tested.**

- PostgreSQL, which is not asked yet (slice 3).
- An encrypted SQLite database. The registry's connection has the key applied, but no test starts one hand-edited.
