# A built server checks its SQLite tables against the migrations at start

This page is the record the next release's notes copy under its own heading, because a program that started on 0.2.6 can be refused now. It is not a release's notes by itself.

## What changed

A server built with `corvid build --target=server`, and a job runner built with `--target=jobs`, check at start that `migrations/`, in the folder they are started in, holds every SQLite table change the program declares. This is the check `corvid serve` and `corvid jobs run` already make. When a change has no migration, the built program refuses to start with the same sentence, under its own name:

```text
`main_server` did not start: the program declares changes no migration holds yet: database `desk`: …; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

## Who is affected

Only a built program whose source declares a SQLite change that no migration holds. On 0.2.6 such a server started, and its first write could fail. On Postgres nothing changes.

## What to do

Run `corvid migrate plan`, review the migration it writes, and run `corvid migrate up`. Then start the same binary again. The migrations are read at each start, so there is no need to build again. Start the built program in the folder that holds `migrations/`, as you start `corvid serve`.

No answer under `corvid serve` or `corvid jobs run` changed.
