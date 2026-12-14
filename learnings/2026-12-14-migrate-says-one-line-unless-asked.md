# 2026-12-14: `corvid migrate status` and `up` say one line

```console
$ corvid migrate up
applied 3 migrations to board.sqlite: 001_create_card.sql, 002_create_selection.sql, 003_create_reply.sql

$ corvid migrate status
board.sqlite is up to date: 3 migrations applied, none pending
```

The `name: value` fields that used to follow (`applied_count:`, one `migration:` line per file with its checksum, and the rest) are printed with `--details`:

```console
$ corvid migrate status --details
```

If a script of yours reads those fields, add `--details`. When the migration files and the database's history disagree, each disagreement is still listed, on a `drift:` line, and the command exits `1`.

`corvid migrate down` is unchanged.
