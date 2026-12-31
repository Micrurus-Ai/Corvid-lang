# The start check finds a key for a role that only reads

## What it is

When it starts, a server compares each PostgreSQL table with its declaration. A server whose role may only read its tables was refused: "`shelf` is declared the key but is not the stored key; changing a table's key is not planned, so create a new table". The key was there. PostgreSQL's `information_schema` lists a table's constraints only for a role that may change the table, so to one that may only read it every table seemed to have no key.

Giving an app that only shows data a role that only reads is ordinary care, and the message sent its author to make a new table.

Found by reading, in a review of #1108, and shown by a test.

## What changed

The key is read from `pg_catalog`, which any role can read, as the indexes beside it already were. `corvid migrate` asks the same query. A column that the key's index only carries, `PRIMARY KEY (id) INCLUDE (title)`, is not part of the key; the first version of this change took it for one, and the review of the pull request found that.

## Tested

On Linux with PostgreSQL 16: `a_database_its_migrations_built_is_as_declared.rs`, nine tests, two of them new. One makes a role with `USAGE` on the schema and `SELECT` on its tables, and compares the reading list's tables as that role: they are as declared, and a column changed by hand is still found. On the code before this change it fails with the message above. The other holds a table with a carried column to be as declared; it fails on the first version of this change.

## Not tested

- A whole server started with such a role. What else a start asks of the database was not looked at.
- Windows and macOS.
