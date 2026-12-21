# An index matches by its columns, not its name

Readiness items 254 and 258.

## The problem

The planner derives the indexes a table needs from the program's queries and `unique` lines, and names each one (`extraction_jobs_by_owner_id`). It then decides whether a stored table has an index by looking for that **name**. An index a person wrote by hand on the same columns under their own name (`extraction_owner`) does not count. So:

- `corvid migrate plan` writes a second index beside the first. The table carries two identical indexes, and every write updates both.
- The start check, and now `corvid migrate up` on PostgreSQL, refuse a database that already serves the query.

The reading list hit this on both engines. Its SQLite migrations hold both `extraction_owner` and `extraction_jobs_by_owner_id`, and its PostgreSQL migrations needed a third file to add the same duplicate.

## The design

A stored index is read with its shape, not only its name:

```rust
pub struct StoredIndex {
    pub name: String,
    pub columns: Vec<String>,   // in key order; empty when any key is an expression
    pub unique: bool,
    pub partial: bool,          // has a `WHERE`
    pub method: String,         // `btree`; on PostgreSQL also `hash`, `gin`, `hnsw` and others
    pub operator_classes: Vec<String>, // each key's, in order; empty on SQLite
    pub plain_keys: bool,       // every key compares as its column does
}
```

A key is *plain* when it compares as its column does. On PostgreSQL that is the type's default operator class and the column's own collation, read from `pg_opclass.opcdefault` and `pg_index.indcollation`. On SQLite there are no operator classes, and no pragma reads a column's collation, so a key is plain unless the index's `CREATE INDEX` statement names a `COLLATE`; an index a key or `UNIQUE` makes has no statement and always uses the column's.

A declared index is **served** by a stored index when:

| Declared | Served by a stored index that is |
| --- | --- |
| a lookup for queries (`index (owner, id) for …`) | a B-tree with plain keys, not partial, on exactly these columns or on more columns that begin with them, unique or not |
| a `unique` line (`no two rows share (a, b)`) | a unique B-tree with plain keys, not partial, on exactly these columns |
| `searched approximately` | HNSW with `vector_cosine_ops`, not partial, on exactly its column |

An index carrying the planner's own name for the declaration always serves, as before.

These rules are how both engines use an ordered index. An index on `(owner, id, spent)` answers a lookup on `owner` and `id`. A unique index on `(a, b, c)` does not stop two rows sharing `(a, b)`, so a `unique` line needs its exact columns. A partial or expression index answers only some queries, so it never counts. A hash or GIN index answers no range and no order, and a key in another collation or operator class orders rows otherwise, so a lookup needs a B-tree with plain keys. `nearest` ranks by cosine distance, so an HNSW index with L2 or inner-product distance, or an IVFFlat index, does not serve `searched approximately`: PostgreSQL would not use it for the query, or would return rows ranked by another distance.

The method and the operator class the planner writes for an approximate index are `APPROXIMATE_METHOD` and `APPROXIMATE_OPERATOR_CLASS` in `indexes.rs`; the `CREATE INDEX` it writes and the rule above both read them.

Dropping does not change. The planner drops only an index carrying its own prefix that no declaration needs. It never drops one a person wrote, even when that one now serves a declaration.

## Where it lives

- `plan_index_changes(table, stored: &[StoredIndex])` decides "served" with the rules above. It is the one decision, used by the planner, the migrations check, the start check and `corvid migrate up` on PostgreSQL alike.
- `MigrationHistory::stored_indexes` returns `StoredIndex`es. SQLite reads `pragma_index_list`, `pragma_index_info` and each index's statement in `sqlite_stored_indexes`. PostgreSQL reads `pg_index`, `pg_am` and `pg_opclass` in `postgres_catalog::STORED_INDEXES_SQL`. Each engine keeps one reader, as today.

## Three tiers

Nothing here is seen by the interface or an assistant directly. The gain is on the backend: a database someone shaped by hand is judged by what it can answer, so the start check refuses only what would really fail or slow.

## Stability

A program whose database holds the planner's named index sees no change. A database that holds only a hand-written index with the same shape stops being refused at start, and `corvid migrate plan` stops proposing a duplicate for it. No database that started before is refused now. A planned migration that would have added a duplicate is no longer written; one already written and applied stays, and is harmless.

## Out of scope

- Telling the reader which hand-written index serves a query. `plan` says nothing when nothing is needed.
- Dropping a duplicate the planner wrote earlier.
