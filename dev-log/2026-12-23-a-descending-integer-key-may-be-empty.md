# A descending integer key may be empty

Readiness item 204.

## What was wrong

SQLite makes a table's only `INTEGER PRIMARY KEY` column its row id, which can never be empty. The migration check reads such a column as never empty even when the catalog does not say `NOT NULL`. But `id INTEGER PRIMARY KEY DESC`, written on the column, is not the row id and can hold an empty value. `pragma_table_info` reports the two the same way, so a table another tool filled with an empty key passed the check, and reading that row failed at run time.

## What changed

`sqlite_stored_columns` asks SQLite whether it gave the key an index of its own, using `pragma_index_list` where `origin = 'pk'`. The row id has no such index. A `DESC` key written on the column has one, and is read exactly as stored.

## Decisions

- **Ask SQLite, don't read the statement.** The item suggested reading `DESC` out of the `CREATE TABLE` text. That would treat `PRIMARY KEY (id DESC)`, written on the table, as not the row id, but SQLite does make that the row id. The index gives SQLite's own answer for every form, with no parsing.
- A `WITHOUT ROWID` table's key is indexed too, and its catalog already says `NOT NULL`, so it reads as never empty without the rule.

## Tested

- `a_sole_integer_key_is_never_empty_only_where_sqlite_makes_it_the_rowid` checks six forms: plain, `ASC`, `DESC` on the table, `DESC` on the column, `WITHOUT ROWID` and `INT`. For each it compares what the check reads with whether SQLite itself keeps an empty key. With the index check removed it fails on exactly the `DESC` column form.
- The runtime's table tests (91), and a_key_the_table_numbers, migrate, migrate_trusts_the_database, tables_migrate, serve_missing_tables, migrate_rekey and tables_embedding_columns.

## Not tested

- PostgreSQL, which has no row id and is read by its own catalog query. Nothing there changed.
