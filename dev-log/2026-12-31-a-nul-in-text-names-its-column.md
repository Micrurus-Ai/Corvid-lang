# A NUL in text names its column

Readiness item 1193.

## Decisions

- **The write is refused before it is sent,** where the values are bound to their columns, so the failure can name the column. It is the failure it was: the same kind, which `try` can catch. Inside an `atomic:` block, that also leaves the transaction usable, where PostgreSQL's own error ended it.
- **The text is not shown.** It is a value, and values are kept out of database errors.
- **A query, and text inside a value stored as JSON, are told in the same words without a column,** by the code PostgreSQL gives the failure: which value it was is not known there.
- **SQLite still stores it.** The list asked for the same failure on both. Refusing it on SQLite would stop programs that run today, and `docs/stability.md` asks for more notice than a fix gives. Item 1193 stays open for that half.

## Tested

On Linux (WSL): the runtime's table tests (106). A query and a JSON value with such text, on a PostgreSQL 16 server started for the test. The line the failure gives was run on `corvid run`: `"a\0b"` loses its NUL.

## Not tested

A whole program that saves such text on PostgreSQL, on either engine. Both write through the function the unit test holds.
