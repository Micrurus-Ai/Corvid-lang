# On PostgreSQL, `corvid migrate up` says when the migrations do not make what the program declares

On SQLite, `corvid migrate up` and `corvid migrate status` have long refused when the migrations leave out a declared table, column or index. On PostgreSQL they now do too. Once every migration is applied, they compare the live database with the program's declarations, and exit 1 naming what differs:

```text
the database does not hold what the program declares, after every migration: database `library`: table `Shelf`: change `title` from an optional `String` to `String`; the migration fails, changing nothing, while any row has no value; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`; if the database was changed by hand, put it back as its migrations made it
```

What to know:

- **The migrations `up` applied stay applied.** The refusal tells you what is still missing; `corvid migrate plan --scratch …` writes the migration for it.
- **`status` waits for pending migrations.** While a migration is pending, `status` says so and does not compare, since the pending migration may make the difference.
- **Nothing is written.** The comparison reads the database's catalog inside a transaction it never commits.
