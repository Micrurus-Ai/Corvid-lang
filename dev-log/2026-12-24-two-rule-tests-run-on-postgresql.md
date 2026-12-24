# Two rule tests run on PostgreSQL in CI

Closes readiness item 310 with Desktop's #1276.

`a_rule_on_an_optional_field` and `at_most_places_on_a_decimal` each run on every engine, PostgreSQL included when `CORVID_TEST_POSTGRES_URL` is set. Their tables have a numbered key, which PostgreSQL refused (`E0618`) until #1276, so the PostgreSQL job left them out. #1276 builds the key on PostgreSQL and added the other tests item 310 named. Desktop asked that these two join once it was in, and this change adds them to the job's `cargo test` line.

## Tested

- Both ran against PostgreSQL 14 on this Mac, from a database made for the run and dropped after: `a_rule_on_an_optional_field` 5 passed, `at_most_places_on_a_decimal` 7 passed. Each test file reads `every_engine()`, so the PostgreSQL half ran.

## Not tested

- The CI job itself runs on this pull request.
