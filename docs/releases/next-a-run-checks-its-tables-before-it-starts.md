# A run checks its tables before it starts

This page is the record the next release's notes copy under "What a correct program sees" and "What was fixed". It is not a release's notes by itself.

## `corvid run` and `corvid act` refuse to start on a database that is not as declared

Before any of the program runs, `corvid run` and `corvid act` now make the check `corvid serve` makes before it listens. Each table the program declares must be in its database, with each declared column, stored as declared, and on SQLite the files in `migrations/` must hold every declared change.

Before, they started on whatever the database held:

- After a column's type changed in the source with no migration, the program ran on the table as it was. `corvid migrate plan` refused that same change.
- After a column was added or renamed with no migration, a read of an optional column gave `None` for every row, and a read of any other stopped with "the database holds Null", though the column was not there.

Now:

```text
error: `corvid run` did not start: table `Book` of database `library` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

The words are the ones `corvid serve` refuses with, under each command's own name. The refusal is the same whether `corvid run` would have run the program as native code or on the interpreter. The command exits 1 and nothing of the program has run.

### Who is affected

A program run against a database that its migrations did not bring to its declarations. A program whose database was made by `corvid migrate up`, and whose declarations match its migrations, starts as before.

### What to do

Run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`. When `plan` refuses a change, such as a column's type, change the declaration as it says.

## A program that declares a table needs it migrated, even for a run that never uses it

The check covers every table the program declares. A program that declares a table and whose run never read or wrote it started without a migration before. It does not start now:

| | Before | Now |
| --- | --- | --- |
| `corvid run` on a program that declares `Book`, never reads it, and was never migrated | runs | `` `corvid run` did not start: table `Book` of database `library` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up` `` |

The reason: which statements a run reaches depends on its input, so a check on the path taken would let a program run one day and read a table wrongly the next. `corvid serve` checks every declared table for the same reason.

What to do: `corvid migrate plan`, then `corvid migrate up`, once. `corvid test` is unchanged: a test has a database of its own and needs no migration.

## `corvid serve` and the job workers exit 1 when they refuse to start on their tables

`corvid serve`, `corvid jobs run` and `corvid schedule run` exited 2 when a table was missing or not as declared. They exit 1, as a built server and `corvid run` do. The words are unchanged. A script that tests for a status of exactly 2 from one of them needs changing.

## An absent column is called absent

An operation that meets a column the program declares and the stored table does not have says so, with the commands that add it, in place of SQLite's or PostgreSQL's own words:

```text
database `library`: table `Book` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

With the start check, a program meets this only when its table is changed while it runs, or when it was built with `corvid build` and started on its own.

## Not yet

A program built with `corvid build` and started on its own does not make the start check. It stops at its first operation on a missing table or an absent column, and it starts on a column whose type changed. A built server (`corvid build --target=server`) and a built job runner do make the check.
