# A migration is planned in a schema of its own

Readiness 1167. On PostgreSQL, `corvid migrate plan` needed an empty scratch database and refused one that held tables, so a person with one database planned the first migration and was stuck at the second. The design is in [planning a migration in a schema of its own](../docs/proposals/planning-a-migration-in-a-schema-of-its-own.md), read before building by the session that owns the documentation, which asked for five things that are folded in: a check after each statement rather than each file, a test of a write only the lock check sees, sequences recorded with tables, settings read back, and every test in the weakest configuration.

## What changed

- `corvid migrate plan --in-its-own-schema` plans in the program's own database, read from its `database` block.
  - Everything happens in one transaction that is never committed, inside a schema the plan creates, so the rollback removes it.
  - `--in-schema NAME` uses an empty schema the person made instead, for a role that may not create one.
- Refused before anything runs:
  - a migration that names a schema;
  - an extension the database does not have, and `ALTER` or `DROP EXTENSION`;
  - anything that acts outside the transaction (`dblink`, `COPY ... TO`, `lo_export`, the server's file functions, ending other connections, `setval`).
- Refused after the statement that does it:
  - a write lock on a table or sequence outside the planning schema;
  - a changed `search_path`, `lock_timeout`, `statement_timeout` or role;
  - waiting two seconds for a lock, or running ten.
- The migration scanner, which found `BEGIN` and `COMMIT`, now has a file of its own and splits a file into statements. Two new cases are held by tests: an `E'...'` string with `\'` in it, and a `CASE ... END` inside a `BEGIN ATOMIC` body.
- `--scratch`'s refusal of a database that holds tables names the new flag.
- The reference, the command reference and the book's chapter on tables say how, including that a refused `nextval` leaves a gap in a live sequence, and that a live table can be held for at most ten seconds by a statement the plan then refuses.

## Made stronger

The query that asks whether the embedding record table exists found one anywhere on `search_path`, while every other catalog query reads only the current schema. A plan with `public` on its path would have read the live database's records as its history's. It now reads only the current schema, with a test against PostgreSQL that fails before the change. This query is shared with the start check, where it changes nothing for a database whose record table is in its own schema.

## After review

The automated review found that `SELECT setval('public.notes_id_seq', 1, false);` got past every check before it ran: the schema-qualified name is in a string, which the schema check skips, and the lock check sees the write only after the statement. On PostgreSQL 14 a `setval` inside a transaction that is rolled back keeps its value, so the plan would have moved the application's live sequence backwards and its next rows would have taken ids rows already have; the refusal then said only that the next number skips. `ALTER SEQUENCE ... RESTART` is rolled back, so the lock check is enough for it. `setval` is now refused before anything runs, wherever the word appears, as `dblink` is. The refusal test holds three cases (the reviewer's, one in a `DO` block, and `pg_catalog.setval`), each leaving the database as it was; it failed before the change.

## Tested

On macOS against PostgreSQL 14:
- The four new tests pass. Each runs in a database of its own with `citext` installed in `public`, and compares schemas, rows and sequences before and after:
  - a second plan writes what `--scratch` writes;
  - fifteen refusals leave the database as it was;
  - `nextval` moves only its sequence;
  - a role that may not create a schema is told to name one, and plans in an empty schema it was given, which is left empty.
- These also pass:
  - the record-table test;
  - the scanner's and the refusal list's unit tests;
  - `tables_migrate` against PostgreSQL;
  - `cargo check --workspace --all-targets`.

## Not tested

- PostgreSQL 17 with pgvector, which CI runs. There, `vector` is the extension in `public`.
- A role that signs in on its own: the test takes the role for its session through the connection's `role` setting, so no password is made or stored.
