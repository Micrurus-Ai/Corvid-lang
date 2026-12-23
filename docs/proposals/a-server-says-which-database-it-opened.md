# A server says which database it opened

Readiness item 232, its open part. A SQLite `location` that is relative, such as `location: "desk.sqlite"`, is read from the directory a program is started in. That is true of `corvid serve`, of a built server, and of every other program. Started from another directory, a server used to open `desk.sqlite` there, which made an empty file, and then refused to start because the tables do not exist, telling the person to run the migrations. It never said which file it had opened. The person, whose database sat in the project's directory with every table in it, was told to migrate a database that was fine, and was left an empty file in the wrong place.

## The design

Nothing changes in where a database is looked for. Two things change in what happens when it is not there.

**1. A table never makes its database's file.** A table operation, and a server's start check, opens a SQLite file only if it is there. The file is made by `corvid migrate up`, which still creates it, and by nothing else. An operation on a table whose file is missing fails, and a server refuses to start, without leaving an empty file behind. `std.db`'s own `db_open` is not a table and keeps making the file it is asked to open. An in-memory database (`:memory:`, an empty location) and a `file:` address are opened as before, since they name no plain file to look for.

**2. The refusal names the file and the directory.** When a server refuses to start because tables are missing from a SQLite database, its refusal ends with one more line saying which file that database is, or that it has none:

```text
$ cd /srv && /srv/app/desk-server
error: `/srv/app/desk-server` did not start: 2 tables do not exist in their databases yet:
  table `Ticket` of database `desk`
  table `Note` of database `desk`
run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
database `desk` has no file at `/srv/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/srv`; start from the directory that holds the database, or make it from the project's directory with `corvid migrate up --database /srv/desk.sqlite`
```

The command names the full path, so it makes the file exactly where the server looked, wherever it is run; run from the project's directory, it finds the migrations. A bare `corvid migrate up` finds the program's database only in a project laid out with `corvid.toml`, and elsewhere migrates `target/corvid.sqlite`, so it is not offered alone. A path with a space is put in double quotes.

When the file is there and only some tables are missing from it, the line says which file was opened:

```text
database `desk` is the file `/srv/app/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/srv/app`
```

For an absolute location the clause about the directory is left out, since nothing was read from it. A PostgreSQL location is never named: its connection string can hold a password, and it is not a file. A table operation outside the start check (under `corvid run`, say) says the same, after the table it reached:

```text
database `desk`: table `Note` does not exist in its database yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`; the database has no file at `/srv/desk.sqlite`: its location ...
```

**One implementation.** The line is written by one function in `corvid_runtime::tables` (the new `database_file.rs`), called by the start check (`TablePresence`, which `corvid serve`, `corvid jobs run`, a built server and a built job runner all call) and by the table connection. So both servers say the same sentence, each under its own name.

## Why not resolve the location against the project

The other way to read item 232 is to look for `desk.sqlite` in the project's directory wherever the server is started. It was considered and is not built here:

- **It is a change of meaning.** A program that works today, started from the directory its operator chose, would open a different file after the change. The stability promise ([`docs/stability.md`](../stability.md)) says a change to what a correct program does is never silent, and this one would need its own heading and a warning period.
- **A built server runs away from its project.** It is copied to another machine, often into a directory the build never saw. A project directory baked in at build time can name a folder that does not exist there. Reading from the directory the binary sits in is a different policy again, and a container that mounts its data elsewhere would want neither.
- **It is the rule every other tool follows.** A relative path is read from the current directory in SQLite's own shell, in Python, in Node and in a shell script. A Corvid server that did otherwise would surprise as many people as it helped.
- **It is a consequential choice.** Which file a server writes to is a choice with data consequences, so under the rule against hidden defaults it would be declared, not inferred: something like `location: "desk.sqlite" beside the program` or `from the project`. That is grammar, and grammar is shared with the interface side.

So the later slice, if wanted, is a declared form for where a relative location is read from. It changes grammar and what a program does, so it waits for the owner's written word, and it is filed for that, not built.

## The three tiers

- **Backend.** The server knows exactly which file it opened and from where; it now says so, and it no longer makes a file it cannot use.
- **Interface.** Nothing: the server refuses before it serves a page.
- **AI.** An assistant or coding agent reading the refusal gets the full path and the directory, which is what it needs to fix the start without guessing; before, it was told to run migrations that would have migrated the wrong file.

## Both servers

The start check and the table connection are runtime code that the interpreter and a built program both call, so the same refusal comes from `corvid serve` and from a built server. One test starts each from a directory other than the project's, and checks that each refuses with the line, names the file, and makes no file.

## Out of scope

- Resolving a relative location against anything other than the current directory (above).
- Naming the file in the refusal for a table that is behind its declaration (a missing column). That table's file is there and is the right one, or the table would be missing.
- `std.db`'s `db_open`, which is asked to open or make a file and keeps doing so.
