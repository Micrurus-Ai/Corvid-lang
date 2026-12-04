### The PostgreSQL check reads the embedding model record (MI-2)

This was handed over by Desktop after MI-1 (#175). MI-1 records each embedding column's model in `corvid_embedding_models`, written by planned migrations and compared by `corvid migrate plan`. The runtime's first-use check on PostgreSQL still read the column comment, and new migrations still wrote one, so the same fact was kept twice. [Proposal](../docs/proposals/embedding-models-in-the-migration-history.md).

**Now:**
- `Runtime::check_embedding_models` reads the record table. A statement naming a table that does not exist cannot even be planned, so the check first asks `to_regclass` whether the history has one.
- **An older history keeps working.** When the record table holds no row for a column, or does not exist, the check reads the column comment an older history wrote. A planned migration copies that comment into the record (MI-1), after which the record decides. Another model is refused either way, by name.
- **New migrations write no comment.** `CREATE TABLE` and `ADD COLUMN` no longer emit `COMMENT ON COLUMN`, and `TableEngine::embedding_model_comment` is gone. `embedding_column::comment_identity` stays, as the reader of older histories.
- The driver's test harness records models as a planned migration does, with `create_record_table_sql` and `plan_embedding_records`.

**Decisions:** refusing every database without a record would have broken each deployed PostgreSQL history the day it upgraded, until it planned a migration. Reading the older comment refuses exactly what the record would.

**Proof:** run against a local PostgreSQL in two throwaway databases, dropped afterwards. The stored-column check now finds the model in the record and no comment. `an_older_history_s_column_comment_is_still_read` drops the record table and writes the older comments: reads still work, and another model is still refused. The other embedding-column tests and the migration lifecycle (`tables_migrate`, 9) pass, as do the runtime's table tests (51).
