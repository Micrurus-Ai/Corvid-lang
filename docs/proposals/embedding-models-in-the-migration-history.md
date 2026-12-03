# Embedding models in the migration history

Status: proposed 2026-12-03. Backend only: no grammar, no contract change. Roadmap: "A model change under one declared name is caught only when a row is read" (embedding types, filed by E2b).

## The problem

`Embedding<text_small>` is typed by the model's identity, so a program cannot mix two models' vectors. But the declaration of `text_small` can change, for example from `text-embedding-3-small` to `text-embedding-3-large` at the same length. `corvid migrate plan` then sees nothing to do: the column type `EMBEDDING BLOB(1536)` is unchanged.

- **SQLite:** each stored value carries its model's identity, so every existing row is refused when it is read. The data is safe, but the mistake surfaces in production, one read at a time.
- **PostgreSQL:** the column's comment records the model, and the first use of the table refuses. That is better, but it still happens after deploy.

The planner, which already refuses a dimension change, is where this belongs: before a migration is written and before anything is deployed.

## The design

Each database gets one small table, written only by planned migrations:

```sql
CREATE TABLE IF NOT EXISTS "corvid_embedding_models" (
    "table_name" TEXT NOT NULL,
    "column_name" TEXT NOT NULL,
    "model_identity" TEXT NOT NULL,
    PRIMARY KEY ("table_name", "column_name")
);
```

- **Writing the record:** the migration that creates an embedding column (a new table or an added column) also inserts the column's model identity. This is the identity the trace records and each SQLite value carries (`embedding_column::ir_embedding_identity`).
- **Planning:** the planner applies the history as it does today, then compares each declared embedding column's identity with the recorded one. A different identity is refused, in the words the dimension change already uses: "column `meaning` was made for another model; add a new column, embed the text into it, then retire this one".
- **Renames and retirement:** renaming a column updates its row, and retiring one deletes it, in the same migration.
- **Histories written before this:**
  - on PostgreSQL, the planner reads the column comment the migrations wrote and plans an `INSERT` of that identity. If the comment names another model, the plan is refused.
  - on SQLite, it records the declared identity. The stored values still prove their own model on every read, so a wrong record cannot let a wrong vector through.
- **One record for both engines:** the runtime's first-use check on PostgreSQL reads this table instead of the column comment, and new migrations stop writing comments. The comment stays readable for old histories only.

This is the same table on both engines, written in one place and read by the planner and the runtime. Today the two engines each keep their own record.

## The three tiers

- **Backend:** a model swap is caught by `corvid migrate plan`, in CI, instead of by a failing read in production.
- **Frontend:** nothing changes. The application contract does not expose storage.
- **AI:** the guarantee that a search never compares two models' vectors now holds from planning onward. This matters most when an assistant changes a model declaration: the plan refuses the change and says what to do instead.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Put the identity in SQLite's column type, `EMBEDDING BLOB(1536) <identity>` | Every existing history's type text would change, so the planner would want to rebuild every embedding table. The type also stops being readable. |
| An SQL comment inside SQLite's `CREATE TABLE` text | SQLite keeps the text, but `ALTER TABLE ADD COLUMN` and table rebuilds rewrite it. That record is too fragile. |
| Keep PostgreSQL comments and add a SQLite-only record | Two records of one fact, one per engine, that can drift. |
| Check nothing at plan time, since reads already refuse | The mistake is still found only in production. |

## Slices

- [x] MI-1 (built 2026-12-03). The record table and the planner: created and filled by planned migrations on both engines, compared at plan time, with renames, retirement and older histories (PostgreSQL comments read once). Tests: a swapped model is refused with the new-column advice, a rename keeps its record, an older history is recorded once, and the plan stays a no-op after `migrate up`.
- [x] MI-2 (2026-12-03). The runtime's PostgreSQL first-use check reads the record table, and new migrations stop writing the column comment.

## Non-scope

- Re-embedding the data for the user. The refusal says how, and the work stays explicit.
- Tables a program creates outside planned migrations. There are none today.
