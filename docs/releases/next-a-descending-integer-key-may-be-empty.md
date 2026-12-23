# A descending integer key may be empty

This page is the record the next release's notes copy under "what to change". It is not a release's notes by itself.

## What to change

On SQLite, a table whose only key is written `id INTEGER PRIMARY KEY DESC`, without `NOT NULL`, can hold an empty key. Corvid used to read that column as never empty. It now reads it as SQLite stores it.

If your program declares such a column as `Int`, the server's start check and `corvid migrate status` now say it is not stored as declared. Declare it `Option<Int>`, or add `NOT NULL` to the table.

## What did not change

Every other key form reads as before, including `INTEGER PRIMARY KEY`, `INTEGER PRIMARY KEY ASC`, `PRIMARY KEY (id DESC)` written on the table, and `WITHOUT ROWID` tables. PostgreSQL is unchanged.
