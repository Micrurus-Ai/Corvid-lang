# A server will not start on a PostgreSQL database that differs from its declarations

A server now checks a PostgreSQL database the way it checks a SQLite one: at start, `corvid serve`, `corvid jobs run`, a built server and a built job runner compare each declared table with the database's own catalog. They refuse to start when they find a column whose type or nullability differs, or an index the program's queries need that is not there. The refusal is worded as on SQLite. Here `Note.text` lost its `NOT NULL` by hand:

```text
`corvid serve` did not start: database `desk` is not stored as declared: table `Note`: change `text` from an optional `String` to `String`; the migration fails, changing nothing, while any row has no value; the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`
```

What to know:

- **A database your migrations built starts,** as long as those migrations make what the program declares. Migrations you wrote by hand may make an index under a name of your own. The check knows an index by the name `corvid migrate plan` gives it, so it asks for that one too; run `corvid migrate plan --scratch …` and apply what it writes.
- **The check only reads.** It reads a few catalog rows per table, on a connection from the program's own pool, and never changes the database.
- **What is not checked on PostgreSQL:** whether the files in `migrations/` hold every declaration. That needs a scratch database, which a server does not have. The live database is checked instead. `corvid migrate up` and `corvid migrate status` do not compare the live database yet.
