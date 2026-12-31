# A narrower query gets its index in one migration

## What it is

Corvid derives a table's indexes from its queries. When a query that filtered by `owner` and `paused` was changed to filter by `owner` alone, `corvid migrate plan` wrote a migration that dropped the index on both and made none on `owner`. The dropped one's columns begin with `owner`, so it counted as serving the new query. The migration ran, and the start check then found the index missing and refused the server. A second `corvid migrate plan` put it right.

Found by reading, in a review of #1111, and shown by a test.

## What changed

The planner first divides the stored indexes into those it drops and those it keeps, and only a kept one can serve a query.

## Tested

On Linux: the runtime's 102 table tests, one of them new, and `tables_migrate.rs`. The new test plans the change above: one migration drops the old index and makes the new one, and nothing is then left to do. On the code before this change only the `DROP INDEX` is planned.

## Not tested

The refusal at the start, which is read from the code: it asks the same planner. The PostgreSQL half of `tables_migrate.rs`, which had no database here and runs in the pull request's checks. Windows and macOS.
