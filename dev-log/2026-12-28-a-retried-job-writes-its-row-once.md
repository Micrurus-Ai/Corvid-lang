# A retried job writes its row once

2026-12-28. Found as 831 while building "a retried job repeats no paid call" (#1505), read from the code there and reproduced here. Both engines call the runtime methods changed here; the tests run the interpreter on every kind of write, and a built program on `add`.

## What was wrong

A durable job that fails runs again from its first line, and its journal answers each model and tool call an earlier attempt finished. A table operation never looked: `recorded_table_op` (`runtime/table_replay.rs`) consulted a record only when the run was not a durable job, so in a job every read and write ran live, on every attempt.

Reproduced before the fix, on the interpreter, on SQLite: a job that writes, fails at a tool call and runs again, compared with one run of the same program on a new database.

| The job does | One run leaves | The retried job left |
|---|---|---|
| `Entry.add("milk")` | 1 row; answers "entry 1 r1" | 2 rows; "entry 2 r1" |
| `Note.add("milk")` with `unique text` | "note 1 r1" | "taken by note 1" |
| `Shelf.insert(Shelf(1, "Reading"))` | "inserted r1" | "taken by Reading" |
| `Shelf.get(1)`, then `Shelf.save` with `!` added | `Reading!` at revision 2 | `Reading!!` at revision 3 |
| `Shelf.delete(...)` | "deleted Reading" | "already gone" |
| two `Entry.add` in an `atomic:` block | 2 rows; "1,2" | 4 rows; "3,4" |
| a read, a save and a read in a block | "Reading \| saved Reading! r2 \| Reading!" | "Reading! \| saved Reading!! r3 \| Reading!!" |

A read before the failing step also ran again: a job that read a title, failed, and ran again after the title changed answered the new title for the read it had already made.

## What changed

- **One rule** ([the proposal](../docs/proposals/a-retried-job-writes-its-row-once.md)): in a durable job, a table operation an earlier attempt finished is answered as it was then, and one it had not reached is made. It is the journal's rule for a tool call and a replay's rule for a table operation. An operation is named `call/table:<Table>.<op>/<fingerprint>/<occurrence>`, the name a held request's record already gives it, through the same `DurableJobContext::lookup` every journaled call uses.
- **A write's record is in the table's own database**, in a table `corvid_job_writes`, written in the write's transaction (`tables/job_record.rs`). A write outside an `atomic:` block runs in a transaction of its own with its record; a write inside a block is recorded in the block's transaction, with the reads the block made before it. A read outside a block, and the reads of a block that wrote nothing, go to the job's journal.
- **`runtime/table_replay.rs` is where an operation meets its record**: a replay's trace, a job's record or a held request's. `recorded_table_op` handles a read; `recorded_table_write` a write.
- **`tables/recorded.rs`**: the four writes shared four copies of one closure. They are one `table_write` now, so the write can be run against the table inside the record's transaction. No outcome, name or trace event changed.
- **`tables/transaction.rs`**: the commit and rollback statements are one step (`run_ending`) that the trace-recorded ending and the unrecorded one both run. A job's lone-write transaction is not an `atomic:` block of the program's, so it is not in the trace, and a trace recorded in a job replays as before.
- **Native code**: no call site changed. `ffi_bridge/table_exports.rs` and `atomic_exports.rs` call the `Runtime` methods changed here.

## Decisions

- **A read is answered from the record, not read fresh.** Read fresh, the job's second attempt reads what its first attempt wrote: the `save` then carries other values, matches no record and is made again, and a "not billed yet?" check takes the other branch. A tool that reads the world is already answered from the journal. A held request reads a table it never wrote fresh, because that read is what a reviewer's approval rests on and may be days old; a retry has no reviewer and follows by seconds, so it has no such exception.
- **The record commits with the write.** The journal is in the queue's database (a SQLite file of its own); a table is in the program's (another file, or PostgreSQL). No transaction spans both. With the record in the journal, a job stopped after the write committed and before the journal row was written would write again, and a job's native runner is killed with its worker (#1500), so that moment is reachable. Three designs: say "at least once" in the documentation; find the row by a key stored with it (needs a column on every table, and covers neither a delete nor a conflict); or keep the record in the table's database in the same transaction. The third closes the gap on both database engines with nothing for the developer to write.
- **Refuse, do not degrade.** If the record table cannot be made or written, the write is undone and the job fails, naming the table and what to run. A job never writes without a record.
- **Reads in a block are held until the block's first write**, then written with it; a block that writes nothing sends its reads to the journal after it commits. So a block on a read-only role writes nothing to the database, and a block that committed a write has every read before that write recorded with it.
- **The record table is made on first use**, in the write's transaction, as `CREATE TABLE IF NOT EXISTS`. The planner does not write it (851 below).
- **Stability**: a journal with no table operation resumes; a test builds one by hand. The table's name and columns are held by a test, as the kinds of paid calls are.

## Tested

In WSL on the Windows host, one run each, SQLite unless said.

- **Before the fix**, `cargo test -p corvid-driver --test a_retried_job_writes_its_row_once`, the two built-program tests left out: 1 passed, 6 failed. The table above is the failure of `each_kind_of_write_is_made_once`, which compares every kind and reports them all. The one that passed holds what was already true: outside a job each run writes. (The "before" was taken with the two new lookups switched off in the finished code, after an earlier run on the untouched code showed the same first failure: 2 rows for one `add`.)
- **After**, the same seven: 7 passed. They hold: each kind of write made once and answered as one run answers; a read answered as it was, and the next read fresh; the record a row of `corvid_job_writes` and nothing about a write in the queue's journal; a write whose record cannot be written not made (a trigger refuses every record: no entry is stored, alone or in a block, and the refusal names the table); a block that was undone made again whole, once; a journal with no table operation resumed; nothing recorded outside a job.
- **On PostgreSQL 16** (a local server, a database made for the run and dropped after it): the same seven passed with both engines, 7 passed; `tables_atomic` 3 passed.
- **Built programs**, the two remaining tests: 2 passed. One fails a built program's job after its `add` and runs it again (one row, "entry 1 r1"), then has the interpreter finish a job a built program began, and a built program finish one the interpreter began. The other kills a built program while it waits after its `add` and has the interpreter run the job again: one row.
- `cargo test -p corvid-runtime --lib`: 1222 passed, 2 ignored.
- `cargo test -p corvid-driver` for `tables_atomic` 3, `tables_e2e` 6, `tables_query` 3, `tables_timing` 1, `tables_list_filters` 5, `held_record` 3, `job_journal` 3, `a_retried_job_repeats_no_paid_call` 9, `library_tables` 2, `a_numbered_key_on_every_engine` 2, `native_atomic_blocks` 2, `native_durable_jobs` 4, `native_job_runner` 3, `native_job_runner_tables` 2, `native_table_writes` 5: all passed.
- `cargo test -p corvid-cli` for `jobs` 18, `jobs_actions` 1, `c1_executor_integration` 2, `c3_replay_integration` 2: all passed.
- After merging `main` (which now holds #1505): `cargo check --workspace --tests` finished with no error; `cargo test -p corvid-runtime --lib` 1225 passed, 2 ignored; `a_retried_job_writes_its_row_once` 8 passed with the kill test left out (the built-program test included); `a_retried_job_repeats_no_paid_call` 9, `held_record` 3, `job_journal` 3, `tables_atomic` 3 passed.

## Not tested

- **A job stopped in the instant between a write's commit and anything after it.** No test can stop a process there. What is tested instead is that the row and its record are one transaction (a record that cannot be written leaves no row), and a built program killed a moment after its write.
- **A database role that may not create a table**, on PostgreSQL. The refusal is tested with a SQLite trigger that refuses every record.
- **Two jobs making the record table at the same moment** on PostgreSQL, and many jobs writing one SQLite file from several processes.
- A built program for `insert`, `save`, `delete` and an `atomic:` block in a retried job. It reaches the same `Runtime` methods as `add`, which is tested built.
- A job run by `corvid jobs run` or a durable action in `corvid serve`, retried end to end with a table write. The tests bind a runtime to a job, as the worker does.
- The cost of a transaction and a connection per write on SQLite. Not measured.
- A table with a `Secret` column or an embedding in a retried job.
- Windows and macOS; the full workspace test suite and `scripts/both_engines.py`. CI runs them on the pull request.

## Found

Not filed; reported to the owner's session to number and file.

- **851. `corvid migrate plan` does not write `corvid_job_writes`.** The table is made on first use. A database whose role may not create a table fails a job's first write until someone runs the statement. Stronger: the first planned migration writes it, as it writes `corvid_embedding_models`, and the start check says when it is missing.
- **853. A finished job's rows in `corvid_job_writes` are never removed.** One row per write, holding the row written (835 is the same for the queue's journal). Stronger: the worker removes a job's rows from each database when the job ends for good.
- **855. A write inside a function a prompt calls can still repeat.** The prompt journals the function's result in the queue, and the function's own calls are left out of the journal (`already_journaled`). A job stopped between that write and the function's result writes again. Stronger: the write keeps its record in its database there too. Read from the code.
- **857. A request held for approval has the same two-store gap.** Its table writes are recorded in `held_calls`, in the data directory, after the write commits (`recorded_table_op`, `held_requests.rs`). A run stopped between the two writes again on the next approval. Otherwise a held request's table operations before an `approve` are not repeated, on `corvid serve` and on a built server. Read from the code, not reproduced.
- **859. A job's write outside a block opens a SQLite connection of its own.** It is the path an `atomic:` block takes, once per write. A job that writes many rows one by one pays for each. Stronger: one connection per job attempt. Not measured.
- **861. Not checked: whether every clock read and a `Secret` column's sealed form are the same on a second attempt.** An operation is matched by its arguments, so a row holding a value that differs between attempts is a different operation and is written again.
- **863. Two jobs' first write to a new PostgreSQL database can collide on `CREATE TABLE IF NOT EXISTS`.** PostgreSQL can fail one of two such statements run at once. That job's write is undone and its retry succeeds. Read from PostgreSQL's behavior, not reproduced.
