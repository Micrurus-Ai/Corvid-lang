### `corvid migrate` finds the project's program and its database (market readiness 59 and 60)

**Why.** The dry run of the outsider brief followed the message a missing table gives: "run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`". Neither worked as written inside a project.

- `corvid migrate plan` failed: it needed the source file, where `check`, `run` and `test` find it.
- `corvid migrate up` ran against `target/corvid.sqlite` whatever the program declared, found no migrations and exited 0. The program's `desk.sqlite` stayed empty, and nothing said why.

**What changed.**

- `migrate plan` takes its source as the other commands do: given, or the project's `src/main.cor`.
- `migrate status`, `up` and `down`, with neither `--program` nor `--database`, run against the database the project's program declares, exactly as `--program src/main.cor` would. `--database` no longer has a default in the argument parser, so "not given" can be told from "given the default".
- A program that does not compile is still treated as the project's program, so its errors are shown instead of another database being used.

**Kept, deliberately.** A program with no `database` block keeps its stores in `target/corvid.sqlite`, and the example applications' runbooks migrate that file with a bare `corvid migrate up`. That still works: outside a project, or in one whose program declares no database, the default file is used and printed. Only the case that was wrong changes.

**Tested.** In a new project: the run before migrating gives the message; `corvid migrate plan` and `corvid migrate up`, typed as the message gives them, write the migration and create the table in `desk.sqlite`; the program then runs; `status` reads the same database; `--database` still wins; a project with no `database` block keeps the default by name; outside a project `plan` says what to pass. The existing migrate, table migration and rekey tests pass (26 in all). Not run against the old code; the old behaviour is recorded in the dry run's notes.
