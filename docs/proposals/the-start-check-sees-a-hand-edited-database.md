# The start check sees a hand-edited database

Readiness item 58b. Each server's start check asks two questions today. First, is each declared table and column in the live database? Second, do the migration files hold every declared change? Neither one sees a column whose type or nullability was changed by hand, or an index someone dropped. The migrations hold the declaration and the table has the column, so both checks pass. The difference then shows up at the first query that meets it: as a failure, a wrong conversion, or a slow scan.

## The design

The start check asks a third question: **does each stored table match its declaration?** It uses the comparison `corvid migrate plan` already makes, run on the live database as it stands, read-only.

```corvid
database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int numbered
    subject: String
    priority: Int
```

Someone runs `ALTER TABLE Ticket ...` by hand and leaves `priority` stored as text. On the next start:

```text
$ corvid serve desk.cor
error: `corvid serve` did not start: table `Ticket` of database `desk` is not stored as declared: column `priority` changes from `TEXT` to `Int`; the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`
```

A built server says the same sentence under its own name, from the same runtime function.

- **One comparison.** `compare` in `corvid_runtime::tables::migration_history` splits in two. `replay` runs the migrations on a fresh history. `stored_differences` compares the declarations with whatever a history holds now. `compare` stays as the two in order and keeps its rehearsal step for indexes, so `corvid migrate plan` and `corvid migrate up` behave exactly as before. The start check calls `stored_differences` alone, with nothing replayed and nothing rehearsed, so it never writes.
- **A live history.** `LiveSqliteHistory` implements `MigrationHistory` over the connection the program itself uses. The runtime's registry already holds that connection (`DbRegistry::lookup`), with any encryption key applied. `SqliteHistory`'s catalog reads become functions over a `&Connection`: the columns from `pragma_table_info` with the rowid rule, the indexes from `sqlite_master`, and the embedding records. Both histories call them, so there is one reader of a SQLite catalog. The live history's `run` refuses with an internal error and never executes SQL: the start check must not change a database.
- **Who asks.** `TablePresence` gains a `differs` list next to `missing` and `behind`. The check runs only once a table is present with every column, because then the earlier refusals already explain the database. `start_tables::refusal` (built server and job runner) and `missing_tables::refuse_missing_tables` (`corvid serve` and `corvid jobs run`) already call `TablePresence`, so all four starts ask the question without new wiring. The declared `TableSchema`s come from `DeclaredSchemas`, which the build already carries.
- **The words.** The difference lines are the planner's own summary lines (`TableChange::summary`, `plan_index_changes`'s comments), so the start check and `corvid migrate plan` describe a difference the same way. The fix is new, because neither `corvid migrate plan` nor `up` repairs a hand edit the migrations never made.

## Never refusing a database the migrations made

A start that newly refuses is a change people feel, so it must never refuse a database the migrations built correctly. Two facts hold this:

- **The comparison is the planner's normalised one.** SQLite reports a column's type as written: `integer` or `INTEGER`, `VARCHAR(80)` where the planner writes `TEXT`, a key with or without `NOT NULL`. `plan_table_change` already reads those forms, including the rowid key, which can never hold NULL. It does so every time `corvid migrate plan` compares the declarations with a replay of migrations hand-written or written by an earlier release, and finds nothing to plan. No second, stricter comparison is written.
- **A database built by its migrations is their replay.** `corvid migrate up` runs the same files, in the same order, that the second question replays in memory. Both give the same catalog. The start already refuses unless the declarations match that replay, so this check can only refuse where the live database differs from what its migrations build.

The tests hold both facts. A database built by `corvid migrate up` from hand-written migrations starts: lowercase types, `VARCHAR`, `INT` keys, a key without `NOT NULL`, indexes under other names than the planner's. So does a database built from each example's kept `migrations/` folder (`examples/*/migrations`, `examples/backend/*/migrations`), which the planner wrote as it stood in earlier releases. Only a database changed after its migrations ran is refused.

## Alternatives

- **Compare against the migrations' replay instead of the live database.** That is the second question, which already exists. It cannot see a hand edit, because the hand edit is not in the files.
- **Make `corvid migrate up` repair the drift.** That would write to a production database at start, or on a command that says it applies migrations. A repair is a decision for a person, so the server refuses and names the difference.
- **A second, lighter comparison in the presence check** (types only). Rejected under the single-source rule. The planner already knows how a stored SQLite type maps to a declared one, including SQLite's rowid key, which can never hold NULL. A second copy would drift.
- **Warn and start.** Rejected: refuse, never degrade. A server that starts with a column stored differently from its declaration fails later, at a worse time.

## The three tiers

- **Backend:** a database changed by hand is caught at start, with the table, the column and what differs, instead of at the first query.
- **Interface:** no change. A form never meets a column that cannot store what it sends.
- **AI:** no change. An assistant's action call never reaches a table that is not as declared.

## Both engines

Rule 21 is met by construction. The interpreter's servers and the built ones call the same runtime function, with the same `TableSchema`s, and one test starts `corvid serve` and the built server on the same hand-edited database and compares the sentences.

## Stability

A server that starts today can be refused afterwards, and only when its database was changed after its migrations ran. Such a server fails, or answers wrongly, at the first query that meets the difference. The release notes list the new refusal under "what a correct program sees", with its sentence, which names the table, the column and what to do. No other answer changes.

## Slices

1. **Refactor**, two commits that only move code: split `compare` into `replay` and `stored_differences`; and turn `SqliteHistory`'s catalog reads into functions over a `&Connection`. The planner's and the start check's tests pass unchanged.
2. **SQLite:** `LiveSqliteHistory`; `TablePresence` gains `differs`; the refusal sentence; one test that starts both servers on a hand-edited database (a column's type changed, then an index dropped) and compares their sentences, and both start once the database is put back.
3. **PostgreSQL** (readiness 205): a live history over the runtime's pool. The runtime's Postgres connection is async and `MigrationHistory` is sync, so this slice decides how to bridge them, either an async history trait or a blocking read on the runtime's handle, and is designed then. Until it ships, a Postgres database is not asked this question. The reference page says so, and 205 stays open.

## Out of scope

- Constraints the planner does not compare (checks, foreign keys). The start check sees what the planner sees.
- A database that cannot be reached is a warning, as it is for the presence check today.
