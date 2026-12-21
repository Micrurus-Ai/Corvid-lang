# A built server checks its tables against the migrations

Slice 2 of [A built server checks its tables against the migrations](../docs/proposals/a-built-server-checks-its-tables-against-the-migrations.md). Readiness item 58a, the native half. Slice 1 (#1098) moved the comparison into the runtime.

**What was wrong.** `corvid serve` refused to start while the program declared a SQLite change no migration held, for example a column made optional, a new unique index, or a changed type. A built server, and a built job runner, asked only whether each table and column was there. They started, and the difference showed up at the first write, or as a migration that `corvid migrate plan` would write later and that the running server never had.

**What.**

- `TableSchema`'s columns are plain data: `TableColumn { name, kind, nullable }`, computed by the driver from the checker's type (`TableColumn::of`). Every reader took only those two facts, so this is a refactor with no change in behaviour. The declared table types gain serde, so a build can carry them.
- The folder each database's migrations live in (`migration_folders`) and the start check over every SQLite database (`unplanned_at_start`) moved from `corvid-cli` into `corvid_runtime::tables`. The check returns `UnplannedChanges`, and `sentence()` is the only place it is put into words, word for word what `corvid serve` printed.
- `DeclaredSchemas { databases, tables }` is what a program's migrations must hold. `corvid_driver::declared_schemas` builds it from the same functions `corvid migrate plan` and `corvid serve` use (`declared_databases`, `table_schemas`), so codegen does not derive the tables a second way. `DeclaredSchemas::start_refusal` words the whole refusal, "`<name>` did not start: …".
- `corvid serve` and `corvid jobs run` call `start_refusal` (through `migrate_plan_cmd::startup_refusal`). A server build and a job-runner build carry `DeclaredSchemas` in the runner's facts beside `checked_tables`. The built runner asks after the presence check (`ffi_bridge::start_tables::refusal`), reading `migrations/` in the folder it runs in.

**Decided.**

- **The built job runner asks too.** The proposal named the built server; `corvid jobs run` asks the same question, so the runner that is its native half does too, through the same `start_tables::refusal`. Leaving it out would have been a second gap of the same kind.
- **The declarations are fixed at build; the migrations are read at each start.** A migration written after the build, the usual way a schema change is deployed, counts without building again. The new test holds this: it writes the migration after the build and starts the same binary.
- **A build whose declared tables cannot be read stops.** It does not ship a server with an empty check. The program has already compiled at that point, so this does not happen in practice.
- **When the migrations folder cannot be read,** `corvid serve` stops with that error as before. A built program prints the same words after "`<name>` did not start:". The refusal sentences themselves are identical. Recorded in the proposal under out of scope.

**Tested.**

- `built_server_tables::both_servers_refuse_a_change_no_migration_holds_in_the_same_words`: one project is migrated, then a column is made optional. `corvid serve` and the built server both refuse, and the sentence after each one's name is compared for equality. `corvid migrate plan` and `up` then run, and both servers start and answer. With the built check turned off, the test fails because the built server starts.
- Also run and passing: `built_server_tables`, `serve_missing_tables`, `worker_tables`, `migrate`, `migrate_in_a_project`, `migrate_says_what_it_did` and `tables_migrate` (corvid-cli); `native_job_runner_tables`, `native_job_runner` and `a_jobs_calc_checked_argument_is_refused_alike` (corvid-driver); the corvid-runtime and corvid-codegen-cl library tests; the binary's migrate unit tests.
- `native_job_runner_tables` built its runner over a database whose tables a helper created directly, with no migration, and started it in the crate's own folder. The runner now refuses that, as `corvid jobs run` does. The helper (`TestDatabase::migrate_tables_in`) now writes what it runs as a migration file, and the runner starts in the project's folder.

**Not tested.** Postgres: neither server runs this check there (item 205). A built server started from a folder other than its project, which reads that folder's `migrations/`, the same way `corvid serve` does.
