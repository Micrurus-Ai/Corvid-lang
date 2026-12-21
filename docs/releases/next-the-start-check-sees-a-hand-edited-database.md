# A server refuses to start on a database changed by hand

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

At start, `corvid serve`, `corvid jobs run`, a built server and a built job runner now check that each table, on SQLite or PostgreSQL, is stored as the program declares it. Before, they checked only that each table and column was there, and that the migration files held every declared change. A column whose type or nullability was changed by hand after the migrations ran passed both checks, and showed up at the first query that met it.

Now the server refuses to start, naming the database, the table, the column, what is stored and what the program declares:

```text
`corvid serve` did not start: database `desk` is not stored as declared: table `Note`: column `text` is stored as `Int`; the program declares `String`; the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`
```

## Who is affected

A program whose database was changed after its migrations ran. A SQLite database built by `corvid migrate up` from its migrations is never refused, including one built from hand-written migrations or from migrations an earlier release wrote.

On PostgreSQL, a server never checked its tables against the declarations before. It now does so from the live catalog, so a database whose hand-written migrations left out an index the program's queries need is refused too, naming the index. Run `corvid migrate plan --scratch` to write the migration that adds it.

## What to do

Put the table back as the migrations made it. If the change should stay, declare it in the program and run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`.

## On PostgreSQL, `corvid migrate up` and `status` check the declarations

Once every migration is applied, `corvid migrate up` and `corvid migrate status` on a PostgreSQL database now compare the live database with the program's declarations. They exit 1, naming each table, column or index no migration makes, as they already did on SQLite. The migrations `up` applied stay applied. Run `corvid migrate plan --scratch` to write the missing migration.

## An index you wrote yourself counts, whatever its name

An index counts by its columns, not its name. A database that holds a hand-written index on the columns a query needs is no longer refused at start, and `corvid migrate plan` no longer writes a duplicate of it. A `unique` line still needs a unique index on exactly its columns. Nothing that started before is refused now.
