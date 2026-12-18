# A job runner checks its tables before it reads its job

`corvid jobs run` and `corvid schedule run` check the program's tables
before they take work. The single-job binary that `corvid build
--target=jobs` writes did not. Started by a worker of one's own, with a
table missing, it read its job and failed it at the table's first use.

The driver now hands the job runner every table the program declares,
the same list a built server's runner gets (`checked_tables`). Before
the runner reads its job, it asks the runtime's `TablePresence` about
them. While a table is missing or behind its declaration, it refuses in
the workers' words, with its own file name, and exits with 1. It records
no outcome and leaves the job in the queue untouched, so no retry is
spent on a database that is not ready.

The check runs on every start, including under `corvid jobs run`, which
has already checked. That costs a few catalog queries per job, against a
process started per job. Skipping it when a worker says it has checked
would mean a second path to keep right, and would miss a table dropped
while the worker runs. One path was kept.

A built server's runner and the job runner share one small function for
the question and its warnings (`ffi_bridge/start_tables.rs`), moved out of
the route runner in its own commit.

Tested: `native_job_runner_tables.rs` passes, including the new
`a_runner_started_directly_refuses_until_its_tables_are_migrated`. It
builds the runner, runs it on a database with no tables, and compares its
words with the interpreter's check under the runner's name. It then
migrates and runs the same job to success. It replaces
`a_job_whose_table_is_missing_fails_as_the_interpreter_does`, whose
behavior this change removes. `cargo check --workspace --all-targets`
passes.

Not tested here: PostgreSQL (SQLite only), a table that is behind rather
than missing (the same `TablePresence` call, held by the built server's
and the workers' tests), and the built server's own table tests after
the move, which CI runs.
