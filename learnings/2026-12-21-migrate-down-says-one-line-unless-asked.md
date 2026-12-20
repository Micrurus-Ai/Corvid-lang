# `corvid migrate down` says one line unless asked

`corvid migrate down` answers in one sentence, as `status` and `up` do:

```text
$ corvid migrate down
rolled back 001_create_ticket.sql on desk.sqlite
```

Other answers: `nothing to roll back on desk.sqlite`, `would roll back 001_create_ticket.sql on desk.sqlite. A dry run changes nothing` with `--dry-run`, and `cannot roll back ... Add the reviewed rollback SQL at ...` when the reviewed file is missing. When the migration files and the database's history disagree, each disagreement follows on a `drift:` line.

`--details` adds the `name: value` fields after the sentence (the counts, the migration rolled back, its rollback SQL file, `state_updated` and `mutation_intent`), for a script or a closer look. A script that read those fields from `down` adds `--details`, as it already does for `status` and `up`.
