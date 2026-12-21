# On PostgreSQL, `corvid migrate up` and `status` check the declarations

The last part of readiness item 205. Its server half was the PostgreSQL start check.

**What was wrong.** On SQLite, `corvid migrate up` and `status` replay the migration files in memory and refuse when the result lacks a declared table, column or index. On PostgreSQL neither command looked: replaying needs a scratch database, which only `plan` is given. A hand-written PostgreSQL migration that left a column optional, or left out an index the queries need, applied cleanly. The difference only appeared at the server's start, or at the first query.

**What.**

- `corvid_runtime::tables::unplanned_after_applying` asks the planner's comparison (`stored_differences`, without rehearsing) of a live database whose migrations have all been applied. It returns the same `UnplannedChanges` the SQLite replay returns.
- `UnplannedChanges::applied_sentence` words it. On a live database a difference means either no migration makes the change, or the database was changed by hand, so the fix names both.
- `migrate_postgres::cmd_migrate` runs the comparison through the CLI's existing `PostgresHistory`, in a transaction that only reads. It runs once `up` has applied every migration, or for `status` when nothing is pending.
- `Outcome::refuse` is the refusal's steps: say what was applied, then the reason, then the fields with `--details`. SQLite's branch used to hold these inline; both engines now call the method. `Outcome::leaves_every_migration_applied` says when the live database is what the migrations make.
- `migrate_target` loads the program's schemas when any database has tables, not only a SQLite one.
- The tables reference's paragraphs on what each command checks were out of date after the start check. They now describe both checks on both engines.

**Decided.**

- **`status` skips the comparison while migrations are pending.** A pending migration may make the difference go away, and status already says it is pending. On SQLite the replay includes pending files, which a live comparison cannot.
- **The applied migrations stay applied** when `up` then refuses, as on SQLite.

**Tested.** Run against a local PostgreSQL 14.18:

- `tables_migrate::on_postgres_up_refuses_migrations_that_do_not_make_the_declarations`. A hand-written migration leaves `title` optional. `up` applies it, then refuses, naming the database and the column, and `status` says the same. The migration `plan --scratch` writes is then applied and accepted. Without the change the test fails, because `up` succeeds.
- `tables_migrate`'s PostgreSQL lifecycle runs `up` after every planned change, and none is refused.
- `scripts/verify_reading_list_postgres.py` runs `up`, `up` and `status` on the reading list's PostgreSQL migrations, and passes.
- Also passing: corvid-cli `migrate`, `migrate_in_a_project`, `migrate_says_what_it_did`, `migrate_trusts_the_database`, `migrate_rekey` and `a_key_the_table_numbers`; the binary's migrate unit tests; `cargo check --workspace --all-targets`.

**Not tested.**

- A program with several PostgreSQL databases. Each database's tables are filtered as on SQLite, but no test has two.
- `up --dry-run` on PostgreSQL with pending migrations. It skips the comparison by the same rule as `status`, but no test runs it.
