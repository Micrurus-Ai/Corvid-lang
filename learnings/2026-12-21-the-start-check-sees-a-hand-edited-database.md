# A server will not start on a SQLite database that was changed by hand

When a SQLite table is not stored the way the program declares it, `corvid serve`, `corvid jobs run`, a built server and a built job runner refuse to start. This covers a column's type or nullability changed, or an index dropped, after the migrations ran. The refusal names the table, the column and what differs:

```text
`corvid serve` did not start: database `desk` is not stored as declared: table `Note`: column `text` changes from `Int` to `String`, which does not convert every stored value exactly; the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`
```

What to know:

- **A database your migrations built always starts,** including one built from migrations you wrote by hand or that an earlier release wrote. The check compares the way `corvid migrate plan` does.
- **The check only reads.** It never changes the database.
- **To keep a change you made by hand,** declare it in the program, then run `corvid migrate plan` and `corvid migrate up`, so the migrations and the program agree with the database.
- **PostgreSQL is checked too,** from its live catalog: see [the PostgreSQL entry](2026-12-21-the-postgres-start-check-sees-a-hand-edited-database.md).
