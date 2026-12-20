# `corvid migrate` says one line unless asked for more

**Status:** decided 2026-12-14 and built in the same change. Market readiness item 129, second of three messages.

## The problem

`corvid migrate up` on the board starter prints this:

```console
$ corvid migrate up
applied 3 migrations to board.sqlite: 001_create_card.sql, 002_create_selection.sql, 003_create_reply.sql
corvid migrate up
migrations: migrations
state: target/corvid-migrations.json
database: board.sqlite
dry_run: false
applied_count: 3
pending_count: 0
drift_count: 0
migrations_found: 3
migration: 001_create_card.sql sha256:9c84c9fe… status:applied
migration: 002_create_selection.sql sha256:cbda34fb… status:applied
migration: 003_create_reply.sql sha256:d28e2185… status:applied
state_updated: true
mutation_intent: apply_pending
```

The first line says everything a person needs. The thirteen after it repeat it as fields. The second AI tester (2026-12-13) listed this among the messages that do not help. `corvid migrate status` does the same.

## The design

`status` and `up` print the sentence. When the files and the history disagree, they also print one `drift:` line per disagreement, because the sentence says that they disagree and the lines say where.

```console
$ corvid migrate up
applied 3 migrations to board.sqlite: 001_create_card.sql, 002_create_selection.sql, 003_create_reply.sql

$ corvid migrate status
board.sqlite is up to date: 3 migrations applied, none pending
```

`--details` prints the fields after the sentence, exactly as before, for a script that reads them and for looking into a problem:

```console
$ corvid migrate status --details
```

Exit codes do not change.

## Alternatives considered

- **Keep the fields and add `--quiet`.** The common case would stay the long one. The rule here is that what most people run most often is the shortest.
- **Call the flag `--verbose`.** No other `corvid` command has `--verbose`, and it does not say what is added. `--details` does.
- **A `--json` report in place of the fields.** That is the better form for a script, and twelve other commands have `--json`. It is more than this message needs and changes what scripts parse; it is filed as later work. Until then `--details` keeps the existing fields byte for byte.

## What changes for someone upgrading

A script that reads `applied_count:` or `status:applied` from `status` or `up` must pass `--details`. This goes in the next release's notes under "what changed meaning".

## Using all three tiers

Nothing for the frontend or an assistant: this is a command a developer runs. The compiler's MCP server reads the migration history itself, not this output.

## Non-scope

- `corvid migrate down` still prints only fields and no sentence. That is item 61a, and when it gets its sentence it follows this same rule. *Its sentence came with #945; since 2026-12-21 it follows the rule too: one sentence, and the fields with `--details` (readiness item 246).*
- A `--json` report.
