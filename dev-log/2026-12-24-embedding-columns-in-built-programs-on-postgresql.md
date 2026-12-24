# Embedding columns in a built program, on PostgreSQL

Slice 3 of `docs/proposals/embedding-columns-in-built-programs.md`. The proposal is now built in full.

## What changed

- `crates/corvid-driver/tests/native_embedding_columns.rs` runs each of its three programs on every engine available: SQLite always, and PostgreSQL with pgvector when `CORVID_TEST_POSTGRES_URL` is set. The interpreter and the built binary each get their own database on that engine, made by the same migration.
  - Storing and reading back, `nearest` with `where` and `take`, and a database one engine wrote being read by the other: each is compared between the interpreter and the built binary on each engine.
  - The first two tests also compare the answers across engines. A vector, a ranking and its scores are the same on SQLite and PostgreSQL.
- The PostgreSQL job in CI runs that test with `--features local-models`. The model is a small one the test writes, so no provider is called.

## Found and strengthened

- Seven test files had a PostgreSQL half that no CI job ran. Six of them pass on PostgreSQL, and the job now runs them: `a_rule_on_an_optional_field`, `at_most_places_on_a_decimal`, `native_table_queries`, `native_table_reads`, `tables_grounded` and `tables_row_as_json`. So the built program's reads and queries on PostgreSQL were untested in CI until now.
- The seventh, `a_range_on_a_decimal`, uses a `numbered` key. PostgreSQL refuses that by name, as not built (`E0618`). Item 97 built the numbered key on SQLite only, was ticked, and left PostgreSQL with no open item. Filed as readiness 310: number the key on PostgreSQL, then add this test to the job.

## Tested

- With `CORVID_TEST_POSTGRES_URL` pointed at a local PostgreSQL 14 with pgvector: `native_embedding_columns` passed all 3 tests, and no PostgreSQL half was skipped. The six newly listed tests passed. `a_range_on_a_decimal` failed only on its PostgreSQL half, for the reason above, and passes on SQLite.
- The same test without the variable: 3 passed on SQLite.

## Not tested

- CI's PostgreSQL 17 with pgvector 0.8.0 was not run before the push. The pull request's run of the PostgreSQL job is the proof.
