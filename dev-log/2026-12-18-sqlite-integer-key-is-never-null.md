# A SQLite `INTEGER PRIMARY KEY` is read as never null

**What.** Since `corvid serve` and `corvid migrate plan` refuse a table whose migrations do not match its declaration (#837), the reading list's launch check stopped at "change `shelf` from an optional `Int` to `Int`". Its first migration, written by hand, declares `shelf INTEGER PRIMARY KEY` without `NOT NULL`, and `pragma_table_info` reports such a column as nullable. In SQLite that column is the table's rowid and can never hold NULL. The planner now reads it as never null when it is the table's only key column and is declared exactly `INTEGER` (`mark_sqlite_rowid_key_not_null` in `migrate_plan_cmd.rs`). A key of several columns, or one declared `INT` or `BIGINT`, is not the rowid, can hold NULL, and is left as stored. Desktop named those two limits.

**Found on the way.** With that fixed, the reading list's check stopped next on real drift: its extraction queries ask for two indexes on `extraction_jobs` that no migration created. `corvid migrate plan src/extract.cor` wrote them, and they are now the example's `007_extraction_job_indexes.sql`.

**Why it mattered.** The launch-gate job failed on every merge-queue run after #837, for every pull request.

**Tested.**
- `a_sqlite_integer_key_is_read_as_never_null` and `a_sqlite_key_that_is_not_the_rowid_keeps_its_stored_nullability` (unit). The first fails without the fix.
- `tables_migrate::a_hand_written_integer_key_without_not_null_matches_its_declaration`, which fails without the fix. The rest of `tables_migrate` and `serve_missing_tables` pass.
- `scripts/verify_reading_list.py --http-only` and `scripts/verify_reading_list_upgrade.py` pass locally.

**Not tested.** The browser half of the reading-list check (run in CI). A key declared `INTEGER PRIMARY KEY DESC` is not the rowid either, and `pragma_table_info` cannot tell it apart; the planner reads it as never null. The example's Postgres migration has the `(owner, id)` index but not `(paused, id)`; that path is not part of this check and is filed for the example's owner.
