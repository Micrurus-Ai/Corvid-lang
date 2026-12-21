# A built server checks its tables against the migrations

Status: proposed, 2026-12-21.

## The gap

Before it listens, `corvid serve` asks two things about a SQLite database:

1. **Is each declared table and column in the live database?** The runtime asks this (`corvid_runtime::tables::TablePresence`), and a built server (`corvid build --target server`) asks the same question, in the same words.
2. **Does every change the program declares have a migration?** `corvid serve` replays the migration files, in order, into an empty in-memory database. Then it compares the declared tables with what the replay leaves, through the planner's comparison (`compare` in `corvid-cli/src/migrate_plan_cmd.rs`, the one `corvid migrate plan` uses). A change no migration holds stops the start: "the program declares changes no migration holds yet: database `desk`: table `Ticket`: change column `priority` from `Int` to `String`; run `corvid migrate plan`, …".

A built server does not ask the second question. A program whose source changed a column's type, with no migration written, builds and starts. Its first write then fails with the engine's own words. The two servers give different answers to the same program and the same files, which the single-source rule forbids.

## The design

The comparison moves into the runtime, and both servers and the planner call it from there.

```corvid
database desk:
    engine: sqlite
    path: env("DESK_DB")

table Ticket in desk:
    id: Int key
    priority: String      # was Int; no migration written yet
```

```text
$ corvid build --target server desk.cor && ./desk-server
`./desk-server` did not start: the program declares changes no migration holds yet: database `desk`: table `Ticket`: change column `priority` from `Int` to `String`; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

This is the sentence `corvid serve` gives today, under the built server's own name, as the presence check already does.

- **What moves.** `corvid_runtime::tables` gets a new file, `tables/unplanned.rs`, holding:
  - the comparison;
  - the in-memory SQLite history it replays into;
  - the rule that marks SQLite's rowid key as never null;
  - `unplanned_sqlite`, which words the refusal;
  - the rule for which folder holds each database's migrations (`each_history` and `refuse_a_shared_history`, today in `migrate_target.rs`).

  The comparison runs on a history, which is a trait the runtime declares. The runtime implements it for SQLite. `corvid-cli` implements it for a Postgres scratch database, which only `corvid migrate plan` uses, and keeps its `postgres` client. A migration file is passed as a name and a path, so the runtime does not learn `corvid-cli`'s file scanner; the scanner moves too if both need it.
- **What the runtime gains, and what it does not.** The moved code uses only types the runtime already owns: `TableSchema`, `StoredColumn` and the planner's functions are in `corvid_runtime::tables` today. It adds no dependency on a compiler crate, so it does not grow the work of making the runtime depend less on `corvid-syntax`, `corvid-types` and `corvid-ir`. The folder rule takes database names as plain strings, not the driver's declared-database type. The runtime gains one dependency, `anyhow`, already in the workspace. With it, the moved code keeps its error contexts word for word, and no message `corvid serve` or `corvid migrate` prints changes.
- **Who calls it.**
  - `corvid serve`'s start check, `corvid migrate plan` and `corvid migrate up` call the moved functions; their answers are unchanged.
  - A built server calls them at start, after the presence check, with the table schemas the build already embeds (`RouteTable::checked_tables`) and `migrations/` under the directory it runs in, the folder `corvid serve` reads.
- **When it reads the folder.** At every start, so a migration added, edited or removed after the build is seen. That is why the build does not carry the result.

## Alternatives

- **The build carries the planned schema.** The build replays the migrations once and embeds the outcome. The binary would need neither the folder nor the replay at start. But it would answer for the migrations as they were at build time. A migration file added after the build, the usual way to deploy a schema change, would go unseen, and so would one removed. The built server would then pass a start that `corvid serve` refuses on the same files. Rejected: the two servers must answer alike.
- **Compare the live database instead of the migrations.** The presence check already reads the live database. Whether every change has a migration is a question about the files, which the live database cannot answer: it may have been changed by hand. Rejected as a replacement; the two checks stay separate, as they are under `corvid serve`.
- **A second copy of the comparison in the runtime.** Rejected by the single-source rule. The two copies would drift the first time the planner learns a new change.

## The three tiers

- **Backend:** the built server refuses the start that `corvid serve` refuses, with the same sentence, so a deploy fails at start and not at the first write.
- **Interface:** no change. A page never meets a server that started with tables it cannot write.
- **AI:** no change. An assistant's action call never reaches a table the program does not match.

## Stability

A built server that starts today can be refused after this change. That happens only when its program declares a SQLite change no migration holds, and such a server fails at its first write anyway. Under [what may change](../stability.md), a change to what a correct program does needs its own heading in the release notes. The release notes say: "a built server checks its SQLite tables against the migrations at start, as `corvid serve` does". No answer under `corvid serve` changes.

## Slices

1. Move the comparison into `corvid_runtime::tables`, with the history trait, in commits that only move code. The folder rule moves in slice 2, where a built server first needs it. `corvid serve`, `corvid migrate plan` and `corvid migrate up` call the moved functions. Their tests are unchanged and must pass unchanged.
2. A built server calls the moved check at start, in three steps:
   1. **The declared tables become plain runtime data.** A `TableSchema` column holds the checker's `Type` today, and every reader takes only its storage kind and whether it can be empty (`column_kind`). The column becomes a name, a `ColumnKind` and a `bool`. The driver computes those when it builds the schema. This is a refactor with no change in behaviour, and the runtime reads one compiler type fewer.
   2. **The build embeds the declared tables.** `TableSchema`, now plain data, is written beside the presence check's tables in the facts a built server's runner reads (`RunnerFacts`). It holds the program's declarations, fixed at build time. The migrations are still read at every start.
   3. **The check returns a typed refusal.** It names the database and each table with what differs, not a ready-made string. One runtime function words it, and both servers call that function, so they say the same sentence. `corvid-cli` keeps `anyhow` for its own context around it. `anyhow` goes no further into the runtime than the moved comparison.

   A built job runner asks too, before it reads its job, because `corvid jobs run` asks the same question at start: the runner is the job workers' native half, as the built server is `corvid serve`'s.

   One test holds both servers: the same program and the same migrations folder, refused by `corvid serve` and by the built server with the same sentence, and both started once the migration is written.

## Out of scope

- Postgres: `corvid serve` does not run this check on Postgres, which needs a scratch database, so a built server does not either.
- When the migrations folder cannot be read, or a program with several databases keeps its migrations directly in `migrations/`, `corvid serve` stops with that error as an error, and a built program prints the same words after "`<name>` did not start:". The sentences that refuse a change no migration holds are the same on both.
- Where `migrations/` is found when a built server is started from another directory. It reads the directory it runs in, as `corvid serve` reads the one it is started in.
