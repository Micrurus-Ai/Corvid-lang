# Embedding columns in a built program, on PostgreSQL

Slice 3 of `docs/proposals/embedding-columns-in-built-programs.md`. The proposal is now built in full.

## What changed

- `crates/corvid-driver/tests/native_embedding_columns.rs` runs each of its three programs on every engine available: SQLite always, and PostgreSQL with pgvector when `CORVID_TEST_POSTGRES_URL` is set. The interpreter and the built binary each get their own database on that engine, made by the same migration.
  - Storing and reading back, `nearest` with `where` and `take`, and a database one engine wrote being read by the other: each is compared between the interpreter and the built binary on each engine.
  - The first two tests also compare the answers across engines. A vector, a ranking and its scores are the same on SQLite and PostgreSQL.
- The PostgreSQL job in CI runs that test with `--features local-models`. The model is a small one the test writes, so no provider is called.

## Found and strengthened

- Seven test files had a PostgreSQL half that no CI job ran. Four of them now run in the PostgreSQL job: `native_table_queries`, `native_table_reads`, `tables_grounded` and `tables_row_as_json`. Until now, a built program's reads and queries were never tested on PostgreSQL in CI.
- `tables_row_as_json` failed on PostgreSQL only because a list or record column is `jsonb` there, and gives its text back with a space after each `,` and `:`. The value is the same. The test's helper already evens out how each engine gives a value back (a `Bool` as an integer, for example), and now it evens out this too.
- Three use a `numbered` key, which PostgreSQL refuses by name as not built (`E0618`): `a_range_on_a_decimal`, `a_rule_on_an_optional_field` and `at_most_places_on_a_decimal`. Item 97 built the numbered key on SQLite only, was ticked, and left PostgreSQL with no open item. Filed as readiness 310, which Desktop has taken, and which adds the three tests to the job.
- `tables_query`, already in the job, overflows its stack on macOS in a debug build and passes with an 8 MB stack. Linux CI passes. Filed as readiness 314.

## My own mistake

The first push said all six added tests passed on PostgreSQL. They did not: cargo stops at the first test file that fails, and I read its summary as covering all six. Two of them failed in CI. This push was checked with `--no-fail-fast` over the job's whole list.

## Tested

- With `CORVID_TEST_POSTGRES_URL` pointed at a local PostgreSQL 14 with pgvector: `native_embedding_columns` passed all 3 tests, and no PostgreSQL half was skipped. With `--no-fail-fast`, all 21 files in the job's driver step ran. Every one passed except `tables_query`, for the reason above (readiness 314). That file passes with `RUST_MIN_STACK=8388608`, and on Linux CI. `tables_row_as_json` passes on SQLite too.
- The same test without the variable: 3 passed on SQLite.

## Not tested

- CI's PostgreSQL 17 with pgvector 0.8.0 was not run before the push. The pull request's run of the PostgreSQL job is the proof.
