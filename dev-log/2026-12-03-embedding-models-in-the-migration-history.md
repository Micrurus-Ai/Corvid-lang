# 2026-12-03: `corvid migrate plan` refuses a swapped embedding model

**What shipped (MI-1 of [embedding models in the migration history](../docs/proposals/embedding-models-in-the-migration-history.md); launch track item 12).**
- **The gap:** a model changed under one declared name at the same length left every column type the same, so `corvid migrate plan` saw nothing to do. On SQLite each row was refused when read, and on PostgreSQL the table was refused at first use. Both happened after deploy.
- **The record:** each database now gets a `corvid_embedding_models` table, created by the planned migration that first needs it, with one row per embedding column holding its model's identity. That is the identity a trace records and each SQLite value carries.
- **Planning:** the planner reads the record from the applied history and refuses a column whose declared model is another, with the same advice as a dimension change: add a new column, embed the text into it, then retire this one.
  - a `renamed from` moves the record;
  - a retired column's record is deleted;
  - an older PostgreSQL history's column comment counts as the record, and is copied into it once.
- **Check:** after applying the plan, the planner checks that it leaves nothing to record, as it already does for columns and indexes.
- **Code:** `tables/embedding_record.rs`, one pure function planning the record statements for a new table and an existing one alike, unit-tested; `migrate_plan_cmd.rs` and `migrate_postgres.rs` read the history.
- **Test:** the CLI test `an_embedding_column_records_its_model_and_a_swapped_model_is_refused` covers recording, a swap refused, a rename kept, and the plan settling to "already match".

**Decided** (the alternatives are in the proposal): one record table on both engines, rather than SQLite's column type or a comment inside its `CREATE TABLE`, both of which rebuilds rewrite. MI-2 moves the runtime's PostgreSQL first-use check onto the same record, so the column comment stops being a second copy.
