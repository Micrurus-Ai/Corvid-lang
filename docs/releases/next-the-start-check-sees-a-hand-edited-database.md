# A server refuses to start on a SQLite database changed by hand

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

At start, `corvid serve`, `corvid jobs run`, a built server and a built job runner now check that each SQLite table is stored as the program declares it. Before, they checked only that each table and column was there, and that the migration files held every declared change. A column whose type or nullability was changed by hand after the migrations ran passed both checks, and showed up at the first query that met it.

Now the server refuses to start, naming the database, the table, the column and what differs:

```text
`corvid serve` did not start: database `desk` is not stored as declared: table `Note`: column `text` changes from `Int` to `String`, which does not convert every stored value exactly; the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`
```

## Who is affected

Only a program whose SQLite database was changed after its migrations ran. A database built by `corvid migrate up` from its migrations is never refused, including one built from hand-written migrations or from migrations an earlier release wrote. On PostgreSQL nothing changes yet.

## What to do

Put the table back as the migrations made it. If the change should stay, declare it in the program and run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`.
