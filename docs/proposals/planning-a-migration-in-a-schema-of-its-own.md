# Planning a migration in a schema of its own

Status: draft, for the session that owns the front end and documentation to read before it is built. Readiness item 1167.

## What happens today

`corvid migrate plan` works out a new migration by applying every migration already written to a database and comparing what that leaves with the program's tables. On SQLite that database is in memory. On PostgreSQL the person names one with `--scratch ENV_VAR`, and the planner refuses it unless it holds no tables, so it can never be pointed at real data. It applies the migrations inside a transaction and rolls the transaction back.

A person with one database plans the first migration against it while it is empty, runs `corvid migrate up`, and is stuck at the second plan: the database now holds tables and is refused, and nothing says how to get a second one. Hosted PostgreSQL plans often give one database, and creating another needs a privilege the person may not have.

## What we want

```sh
corvid migrate plan src/main.cor --in-its-own-schema
```

The planner connects to the database the program's `database` block declares, with its `tls:` policy, as `corvid migrate up --program` does, so no connection string is typed. Inside one transaction it:

1. records which tables exist outside the planning schema;
2. creates a schema named `corvid_plan_<process id>_<random>`, refusing one that already exists;
3. sets `search_path` for the transaction to that schema alone, plus the schema of an extension the history needs (below);
4. applies every migration, checking after each file that no table outside the planning schema was locked for writing, and stops with a refusal naming the table and the file if one was;
5. compares, writes the new migration file, and rolls the transaction back.

The rollback removes the schema and everything in it. If the planner is stopped or the connection drops, PostgreSQL rolls back the open transaction, so nothing is left behind in any case. The planner never commits.

A person without the privilege to create a schema makes an empty one once and names it:

```sh
corvid migrate plan src/main.cor --in-schema corvid_planning
```

The planner refuses a named schema that holds anything, and works in it the same way. The rollback leaves it empty, as it was.

### What is refused, and why

Each refusal is a sentence that says what to do instead. All of them leave the database as it was.

- **A migration that names a schema** (`public.notes`, `"app"."notes"`). It would write outside the planning schema. Checked before anything runs, by the same scanner that already finds `BEGIN` and `COMMIT` in a migration, so strings, comments and dollar-quoted bodies are skipped.
- **An extension the database does not have.** Corvid writes `CREATE EXTENSION IF NOT EXISTS vector;` for a table with embeddings. Creating an extension changes the whole database, not one schema. When the extension is already installed, the statement does nothing, and the planner puts the extension's schema on `search_path` after the planning schema so `vector(3)` resolves. When it is not installed, the planner refuses and says to install it first (`CREATE EXTENSION vector;`, by the database's owner), or to plan with `--scratch` against an empty database.
- **A write to a table outside the planning schema,** caught after each file. With the planning schema first on `search_path`, an unqualified name only reaches another schema when the history refers to a table it never created (`DROP TABLE IF EXISTS old_notes`, for example, or a table made by hand). The check reads `pg_locks` for this connection against the tables recorded at step 1. This was tried on PostgreSQL 14: `DROP TABLE IF EXISTS live` with `public` on the path took an `AccessExclusiveLock` on the live table, which the check names, and the rollback kept its row. Without `public` on the path, the same statement does nothing.
- **Waiting on a busy table.** `lock_timeout` is set to two seconds for the transaction, so a plan never queues behind the application's own work. A plan that would wait is refused with the table's name.

The planner holds a lock on a live table only from the statement that takes it to the end of that file, and only when the history reaches outside its own tables, which is the case it then refuses. The reference says so.

### Run only when asked

Nothing changes for a person who does not pass one of the two new flags. `--scratch` keeps its meaning. When `--scratch` names a database that holds tables, its refusal now ends with the way forward: plan with `--in-its-own-schema` instead. The planner never picks the program's own database by itself.

## Choices

- **Let `--scratch` accept a database that holds tables.** Rejected: the person named a scratch database, and quietly working inside a live one instead is a consequential choice made for them (no hidden defaults).
- **Create a temporary database.** Needs `CREATEDB`, which hosted plans rarely give. `CREATE DATABASE` cannot run inside a transaction, so a stopped plan leaves a database behind.
- **PostgreSQL's temporary schema (`pg_temp`).** Tables there must be created `TEMP`, so a migration's own `CREATE TABLE` would not land there, and indexes and types behave differently.
- **One flag taking an optional schema name.** Two plain flags read better than an optional value: `--in-its-own-schema` says what happens, and `--in-schema NAME` says which.
- **A connection string flag.** The program already declares its database, and `migrate up --program` reads it from there. Reading it the same way keeps secrets off the command line and gives one source for which database a program uses.

## The three tiers

- **Backend:** the migration history and the program's table declarations are the one source. The planner compares against the same declarations the start check and `corvid serve` read.
- **Interface:** nothing. Planning is a command a developer runs, not something a page shows.
- **AI:** a coding assistant can plan a migration without asking the person for a second database. The command is not an action a program exposes to an agent.

Rule 21 does not apply: this is a tool that works on a program, not something a program does, so there is no interpreter half and native half.

## Stability

Two flags are added and nothing is renamed. `--scratch` behaves as before, apart from one more sentence in its refusal. Migration files written either way are identical, because the plan is the same comparison.

## Slices

1. `--in-its-own-schema` and `--in-schema NAME`, with every refusal above, the reference page and the book's chapter on tables. Tests run against PostgreSQL where `CORVID_TEST_POSTGRES_URL` is set, as the existing migration lifecycle test does:
   - a second plan on a database that already holds the first migration's tables writes the same file `--scratch` writes against an empty database;
   - after the plan, no schema named `corvid_plan_%` remains, and the live rows are unchanged;
   - a migration naming `public.` is refused before it runs;
   - a history that drops a table it never created is refused, naming the table;
   - a missing extension is refused, and an installed one plans;
   - a named schema that holds a table is refused.
2. The `--scratch` refusal names the new flag.

## Out of scope

- Planning for a program whose tables live in more than one database. That is already planned work for `--scratch` too.
- SQLite, which needs none of this.
