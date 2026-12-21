# An index matches by its columns, not its name

Readiness item 254. [Proposal](../docs/proposals/an-index-matches-by-its-columns.md).

**What was wrong.** The planner looked for an index by the name it gives it. An index a person wrote on the same columns under another name did not count. `corvid migrate plan` wrote a duplicate beside it, and the start check refused a database that served the query. The reading list carries the duplicate on both engines.

**What.**

- `StoredIndex { name, columns, unique, partial }` is what `MigrationHistory::stored_indexes` now returns.
  - SQLite reads `pragma_index_list` and `pragma_index_info` in `sqlite_stored_indexes`. It now includes the indexes a table's own `UNIQUE` or key makes, since those answer lookups too.
  - PostgreSQL reads `pg_index` in `postgres_catalog::STORED_INDEXES_SQL`, through the same reader for `corvid migrate` and the start check.
- `StoredIndex::serves` is the one decision `plan_index_changes` uses:
  - a lookup is served by a full index whose columns begin with the declared ones;
  - a `unique` line needs a unique index on exactly its columns;
  - an approximate index is still matched by name.
  The planner, the migrations check, the start check and `corvid migrate up` on PostgreSQL all reach it.
- Dropping is unchanged: only an index with the planner's prefix that nothing needs is dropped.

**Decided.**

- **A longer index serves a lookup; it does not hold a `unique` rule.** That is how both engines use an ordered index.
- **A partial or expression index never serves.** It answers only some rows or some queries.
- **The approximate index stays matched by name,** a narrowing filed as 258.

**Found and filed.** 256: the SQLite planner reads only the exact type names Corvid writes, so a hand-written `INT`, `BIGINT` or `VARCHAR` column is refused. The existing hand-written-forms test hides this by asking for one accepted form of three.

**Tested.**

- `indexes::tests::a_stored_index_serves_by_its_shape_whatever_its_name` and `no_duplicate_is_planned_beside_a_hand_written_index`.
- `a_database_its_migrations_built_is_as_declared::a_hand_written_index_under_its_own_name_serves_its_query`, on SQLite and on a local PostgreSQL 14.18. A hand-written index on `owner` under its own name is accepted, and one on another column is found. Without the change it fails, naming the missing `(owner)` index.
- Unchanged and passing: corvid-runtime `--lib tables`; corvid-cli `tables_migrate` (PostgreSQL included), `migrate`, `migrate_in_a_project` and `serve_missing_tables`; the rest of `a_database_its_migrations_built_is_as_declared`, including an index dropped by hand still being found.

**Not tested.** A PostgreSQL index with `INCLUDE` columns. The reader takes only the key columns (`indnkeyatts`), but no test makes one.
