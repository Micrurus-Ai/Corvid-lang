### A job runner reads and writes a table's rows

A program built with `corvid build --target=jobs` used to refuse a table operation by name. Now each job runs it as the interpreter's job executor does. This is slice 7a of [tables in native code](../docs/proposals/tables-in-native-code.md).

**Changed.**
- `lowering.rs` lets a job runner lower table operations, as a built program and a built server already do. Nothing else was needed: the job runner's `main` already starts the runtime through `emit_runtime_start`, which registers the program's tables. Only a library still refuses, and its message says so.
- `corvid-runtime/src/tables.rs`: the check that a numbered table was created with its key `numbered` treated a table that did not exist as one made before `numbered`. A job on an unmigrated database was told "table `Note` was created before its key was declared `numbered`". That was untrue, and it hid the real problem on every tier. The check now steps aside when the table is absent and runs again once it is there. The write then fails as every operation on a missing table does: "table `Note` does not exist in its database yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`".

**Why no start-up check.** `corvid serve` and a built server refuse to start while a table is missing. The interpreter's job worker does not. A built job runner that refused where the interpreter runs would not be the same program. Adding the check to both changes what the interpreter's worker does today, so it is filed on the backend roadmap ("A job worker starts with tables its database does not hold").

**The three tiers.** A background job is the backend's half of an action that a page or an assistant starts and that finishes later. Its rows are now the same rows whichever runner the job runs on, so a page reading them sees what the job wrote, on either runner.

**Tested.**
- `native_job_runner_tables.rs::a_job_reads_and_writes_rows_as_the_interpreter_does`: five jobs run in order on each side, each on its own migrated SQLite database: a row added, a second, a `unique` value taken, a row read back with its revision, and a row that is not there. Every outcome matches the interpreter executor's, fingerprints included. The runner printed `"note 1 milk"`, `"note 2 bread"`, `"already note 1"`, `"bread r1"` and `"nothing"`, so each job saw the rows the jobs before it wrote.
- `native_job_runner_tables.rs::a_job_whose_table_is_missing_fails_as_the_interpreter_does`: on a database with no tables, the interpreter fails the job with the missing-table words, and the runner exits 1, records no outcome and says the same words on stderr. A worker reads a failure that way (`corvid jobs`, `native_jobs.rs`). Without the `tables.rs` change, this test fails on the "created before `numbered`" words.
- `a_key_the_table_numbers.rs` (6 tests): a table that exists without `AUTOINCREMENT` is still refused with the "created before" words.
- `cargo check --workspace --all-targets`.

**Not tested.**
- PostgreSQL. The job tests run on SQLite only. The runtime's table code is shared with the built program, whose tests run on both engines when `CORVID_TEST_POSTGRES_URL` is set.
- A job runner started through `corvid jobs run` with `[jobs] run = "native"`. The test drives the runner the way that worker does: same environment, outcome record and exit status.
