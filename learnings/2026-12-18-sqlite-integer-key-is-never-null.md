# A hand-written `INTEGER PRIMARY KEY` matches a key declared `Int`

A migration written by hand may declare a SQLite key as `id INTEGER PRIMARY KEY` without `NOT NULL`. SQLite never lets that column hold NULL, so `corvid migrate plan` and `corvid serve` now treat it as matching `key id: Int`, and no change is planned.

This holds only for a table's single key column declared exactly `INTEGER`. A key declared `INT` or `BIGINT`, or a key of several columns, can hold NULL in SQLite, so write `NOT NULL` on it yourself.
