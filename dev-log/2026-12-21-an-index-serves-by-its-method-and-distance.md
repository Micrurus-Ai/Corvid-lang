# An index serves by its method and distance, not only its columns

Readiness item 258, the narrowing 254 left: an approximate index was still known only by its name.

**What was weak.**

- A pgvector index a person wrote for a `searched approximately` column, under their own name, was not counted. The start check refused the database, and `corvid migrate plan` would have written a second HNSW index beside it.
- 254 matched lookups by columns alone. A hash or GIN index on the right columns would have counted as serving a lookup, though it answers no range and no order. The same went for a B-tree whose key uses another collation or operator class, which orders rows otherwise. That was not yet released: 254 is in the same set of pull requests.

**What.** `StoredIndex` carries the index method, each key's operator class, and `plain_keys`: every key compares as its column does. `StoredIndex::serves` then asks:

- for a lookup: a B-tree with plain keys whose columns begin with the declared ones;
- for a `unique` line: a unique such B-tree on exactly its columns;
- for `searched approximately`: HNSW with `vector_cosine_ops` on exactly its column, not partial.

The planner's own name still always serves.

- PostgreSQL reads the method from `pg_am`, the operator classes from `pg_opclass`, and the plain-key test from `opcdefault` and `pg_index.indcollation` against each column's `attcollation`, in the one `STORED_INDEXES_SQL`.
- SQLite has only B-trees and no pragma that reads a column's collation. So a key there is plain unless the index's own `CREATE INDEX` names a `COLLATE`, read word by word outside quoted names (`names_a_collation`). An index a key or `UNIQUE` makes has no statement.
- `APPROXIMATE_METHOD` and `APPROXIMATE_OPERATOR_CLASS` are read both by the `CREATE INDEX` the planner writes and by `serves`, so the two cannot drift.

**Decided.**

- **The distance must be cosine.** `nearest` ranks by cosine distance. PostgreSQL does not use an L2 HNSW index for a cosine query, so such an index serves nothing.
- **HNSW's build options (`m`, `ef_construction`) do not matter.** They change speed and recall, not which rows the query means.
- **SQLite's collation is read from the statement, not compared with the column's.** Corvid never writes `COLLATE` in an index, so an index that names one is a person's choice to order otherwise.

**Tested.**

- `indexes::tests::an_approximate_index_serves_by_its_method_and_distance_whatever_its_name` and `a_lookup_needs_a_b_tree_that_compares_as_its_columns_do`.
- `migration_history::tests::a_collation_is_read_only_where_the_statement_names_one` and `a_sqlite_index_in_another_collation_does_not_serve_a_lookup`, on a real SQLite database.
- `a_database_its_migrations_built_is_as_declared::on_postgres_an_index_serves_by_its_method_and_distance`, against PostgreSQL 14.18 with pgvector, run locally:
  - a hand-written cosine HNSW index under its own name is accepted;
  - an L2 one is found as missing;
  - a hash index for a lookup is found as missing.
  Without the runtime change it fails at the first case. That test file's PostgreSQL half now keeps pgvector in `corvid_extensions`, through the same `keep_extensions_apart` the other table tests use.
- Also passing: corvid-runtime `--lib`; corvid-driver `tables_nearest`, `tables_embedding_columns`, `tables_unique_columns`, `tables_multi_column_keys`; corvid-cli `tables_migrate`, `migrate`, `migrate_in_a_project`, `migrate_says_what_it_did`, `migrate_trusts_the_database`, `serve_missing_tables`, `built_server_tables`, all with PostgreSQL set.

**Not tested.**

- PostgreSQL 17, which CI's PostgreSQL job runs.
- A hand-written B-tree with a non-default operator class, such as `text_pattern_ops`, on a real database. The unit test holds the rule; the SQL that reads `opcdefault` is exercised only by the indexes that are plain.
