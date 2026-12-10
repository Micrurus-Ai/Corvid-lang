# 2026-12-10: `corvid migrate up` and `status` say what they did

Both now begin with one sentence:

```text
applied 1 migration to desk.sqlite: 001_create_ticket.sql
```

Other first lines:

- `would apply 1 migration to desk.sqlite: 001_create_ticket.sql; a dry run changes nothing`
- `1 migration still to apply to desk.sqlite: 001_create_ticket.sql; run `corvid migrate up``
- `desk.sqlite is up to date: 3 migrations applied, none pending`
- `nothing to apply: `migrations` holds no migrations; `corvid migrate plan` writes one from the program's tables`
- `stopped: the migration files in `migrations` and the history of desk.sqlite disagree; nothing was changed`

The `name: value` fields follow, unchanged in name. After `up` they describe the database as the command left it, so a migration just applied is `status:applied` and counted in `applied_count`. Before, they showed the state from before the apply.

`corvid migrate down` still prints only fields (market readiness item 61a).
