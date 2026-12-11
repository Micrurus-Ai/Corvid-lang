# 2026-12-10: deleting the database and migrating again works

`corvid migrate` now reads what has been applied from the database itself. If you delete the database file to start over, `corvid migrate up` applies every migration again:

```text
note: `target/corvid-migrations.json` lists 1 migration as applied, but the database holds no tables, so nothing has been applied to it; the file is not used
applied 1 migration to desk.sqlite: 001_create_ticket.sql
```

Before, it read the state file left beside the old database, said "up to date", and created nothing.

The state file is a copy of the history. It is still used for one case: a database that already holds tables but was migrated before the history was kept inside it.
