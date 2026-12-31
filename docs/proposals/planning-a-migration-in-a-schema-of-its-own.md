# Planning a migration in a schema of its own

Status: read by the session that owns the front end and documentation, with the five changes below folded in, and built with it. Readiness item 1167.

## What happens today

`corvid migrate plan` works out a new migration by applying every migration already written to a database and comparing what that leaves with the program's tables. On SQLite that database is in memory. On PostgreSQL the person names one with `--scratch ENV_VAR`, and the planner refuses it unless it holds no tables, so it can never be pointed at real data. It applies the migrations inside a transaction and rolls the transaction back.

A person with one database plans the first migration against it while it is empty, runs `corvid migrate up`, and is stuck at the second plan: the database now holds tables and is refused, and nothing says how to get a second one. Hosted PostgreSQL plans often give one database, and creating another needs a privilege the person may not have.

## What we want

```sh
corvid migrate plan src/main.cor --in-its-own-schema
```

The planner connects to the database the program's `database` block declares, with its `tls:` policy, as `corvid migrate up --program` does, so no connection string is typed. Inside one transaction it:

1. refuses, before anything runs, what the text shows would reach outside (below);
2. records every table, sequence, index and view outside the planning schema;
3. creates a schema named `corvid_plan_<process id>_<random>`;
4. sets, for the transaction, `search_path` to that schema followed by the schema of each extension the history creates, `lock_timeout` to two seconds and `statement_timeout` to ten;
5. applies every migration one statement at a time, and after each statement reads `pg_locks` for this connection and the four settings back, stopping with a refusal at the first write lock on something recorded at step 2 or the first changed setting;
6. compares, writes the new migration file, and rolls the transaction back.

The rollback removes the schema and everything in it. If the planner is stopped or the connection drops, PostgreSQL rolls back the open transaction, so nothing is left behind in any case. The planner never commits.

A person without the privilege to create a schema makes an empty one once and names it:

```sh
corvid migrate plan src/main.cor --in-schema corvid_planning
```

The planner refuses a named schema that holds anything, and works in it the same way. The rollback leaves it empty, as it was.

### What is refused, and why

Each refusal is a sentence that says what to do instead. The text is read first, by the one scanner that also finds `BEGIN` and `COMMIT` in a migration and now splits a file into statements, so strings, comments and dollar-quoted bodies are skipped:

- **A migration that names a schema** (`public.notes`, `"app"."notes"`). A name before a `.` counts as a schema when the database has a schema of that name, so `notes.id` is not one.
- **An extension the database does not have.** Corvid writes `CREATE EXTENSION IF NOT EXISTS vector;` for a table with embeddings. Creating an extension changes the whole database. When the extension is installed, the statement does nothing, and its schema goes on `search_path` after the planning schema so `vector(3)` resolves. When it is not, the planner says to install it first or to plan with `--scratch`. `ALTER EXTENSION` and `DROP EXTENSION` are refused outright.
- **What acts outside the transaction,** which no lock shows and no rollback undoes: `dblink`, `COPY ... TO` a file or `TO PROGRAM`, `lo_export`, the server's file functions, ending or signalling other connections, and `setval`, which can move a live sequence backwards and is not rolled back (added after review: `setval('public.notes_id_seq', 1, false)` names its sequence in a string, out of the schema check's sight). The whole text is read for these, strings and function bodies too, since `EXECUTE` can run what a string holds. A function an extension provides can still act outside unseen; the reference says plainly that such a migration is planned with `--scratch`.

Then, after each statement:

- **A write lock on a table or sequence outside the planning schema.** This is the second line of defence, and the only one that sees a write from inside a `DO` block or function (`EXECUTE 'DELETE FROM public.notes'`). With the planning schema first on `search_path`, an unqualified name reaches another schema only when the history refers to something it never created (`DROP TABLE IF EXISTS old_notes`). Checking after each statement, not each file, holds a live table only for the statement that took it, and `statement_timeout` bounds that at ten seconds. A sequence is recorded too: `nextval` takes a write lock on it. Its number is not rolled back, so the refusal says the sequence's next number skips.
- **A changed setting.** A migration that runs `SET search_path`, changes either timeout, or `SET ROLE` is refused at that statement.
- **Waiting on a busy table.** `lock_timeout` is two seconds, so a plan never queues behind the application's own work.

This was tried on PostgreSQL 14 before it was built: `DROP TABLE IF EXISTS live` with `public` on the path took an `AccessExclusiveLock` on the live table, a dropped table no longer joins to `pg_class` in the same transaction (so the check compares against identifiers recorded first), and `nextval` on a live sequence took a `RowExclusiveLock` whose effect survived the rollback.

### The weakest configuration

An installed extension usually lives in `public`, beside the live tables, so `public` is on the planning path. Every test runs there.

### Found while building

The query asking whether the embedding record table exists found one anywhere on `search_path`; every other catalog query reads only the current schema. With `public` on the path, a plan would have compared its history with the live database's records. It now reads only the current schema, which is what the start check means too.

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

1. One slice: `--in-its-own-schema` and `--in-schema NAME`, every refusal above, the reference page, the command reference and the book's chapter on tables, and the `--scratch` refusal naming the new flag. The tests run where `CORVID_TEST_POSTGRES_URL` is set, each in a database of its own with `citext` installed in `public` and a live table holding rows and a sequence. Before and after each plan or refusal they compare the schemas, every table's rows and every sequence's last value:
   - a second plan on a database holding the first migration's tables writes what `--scratch` writes against an empty database;
   - a named schema is used and left empty, one holding a table is refused, and a missing one is refused;
   - a role that may not create a schema is refused by `--in-its-own-schema` with the way to name one, and plans in an empty schema it was given;
   - each refusal: a named schema, a missing extension, `DROP EXTENSION`, `dblink`, `COPY ... TO PROGRAM`, `COMMIT`, a `DO` block's `EXECUTE`, an unqualified `DROP TABLE IF EXISTS` that falls through to `public`, an `UPDATE` of a live table, and `SET` of each setting;
   - `nextval` on a live sequence is refused, and the sequence is the one thing that moved.

## Out of scope

- Planning for a program whose tables live in more than one database, which is refused by name. That is already planned work for `--scratch` too.
- SQLite, which needs none of this.
