# A built program checks its tables before it starts

Readiness item 689, its second half. `corvid run` and `corvid act` have checked a program's tables before it runs since #1558. A program built with `corvid build` and started on its own made no such check. It started on a column whose type had changed with no migration and counted the old table's rows. It also started a program whose run never touches its table, with no migration at all.

**What changed.**

- **The build writes the tables into the plain program.** `corvid_codegen_cl::build_program_to_disk_with` takes `StartTables` (every declared table and what the migrations must hold), and `ObjectEntry::Agent` carries it. The driver's `NativeProduct::Entry` build and `build_target_to_disk`'s native arm get the facts from the same functions as the built server and the job runner (`declared_tables`, `declared_schemas`).
- **`main` asks before it reads its arguments.** When the program declares a table, the generated `main` starts the runtime and calls `corvid_entry_check_tables` with that JSON. That runtime function, in `ffi_bridge/start_tables.rs`, asks `refusal`, the same function the two runners ask, so the three questions and their words stay in one place. On a refusal it prints the refusal and exits 1, the status `corvid run` gives. A program with no table carries nothing and asks nothing, so its start costs no more than before.
- **The program's name.** The refusal names the program by the file it was started as, as a job runner's does. The function that works the name out moved into `start_tables.rs` (`started_as`), and the job runner calls it there, so the two use one copy.
- `corvid run --target native` builds without the check, because `corvid run` has asked already.

**Three tiers.** The check is backend-only. It runs before the interface or an assistant can reach the program, so neither sees a program whose tables do not match. Nothing is exposed to an AI.

**Not covered, and filed as 772.** A library built with `--target=cdylib` still makes no check when it is loaded. A call that reaches a missing table returns `RuntimeError` to its host, with the same words, which `library_tables.rs` holds. The pages say so. Stronger: the library's first call asks the same check, and the host learns at once that the library cannot run.

The owner approved this change of meaning on 30 December, with #1558, as "a program won't start until its tables are migrated". It has a release note of its own, because a built program that started before this change can now refuse.

**Tested,** on macOS:

- `a_built_program_checks_its_tables_before_it_starts`: 3 passed. Each test builds the program and starts the binary, then compares status, output and error with `corvid run`'s words. The test was run first without the driver's change: 2 failed, each a built program that printed its answer and exited 0, and the no-table test passed.
- **Twenty-one driver tests started a built table program with no migration beside it,** a state the check now refuses. They now migrate into their own folder (`TestDatabase::migrate_tables_in`, or the new `write_migration_in` and `write_migration_beside` when the tables were made already) and start the program there, as a user would. Tests whose programs query need their tables made from that program, so that the migration carries the index the query needs. Results: `native_atomic_blocks` 2, `native_sealed_columns` 5, `native_table_writes` 5, `native_table_rows_as_stored` 4, `native_table_reads` 6, `native_table_queries` 5, and with `--features local-models` `native_embedding_columns` 3 and `local_embeddings` 7, all passed.
- **Two tests hold a `try` around a database that was never migrated:** `a_try_catches_a_failing_read_on_the_interpreter_and_built` and `a_try_catches_a_failing_query_on_the_interpreter_and_built`. A program `corvid build` makes now refuses that database at start, as `corvid run` does, so their native half builds the way `corvid run --target native` does, with no start check. The failing database stands for one that fails after the start.
- **The shared builder `support/both_engines.rs::built`** now builds as `corvid run --target native` does, with no start check, as its interpreter half runs with none. Its six tests hold the two engines to the same operation on a database each test makes, and `a_numbered_key_on_every_engine` holds the operation's own words for a table made before its key was numbered. CI's PostgreSQL job found it; on SQLite here those six passed after the change, as did the whole `corvid-driver` test suite (229 binaries, none failed).
- Also passed: `a_run_checks_its_tables_before_it_starts` 4, `build_default_target` 3, `native_job_runner_tables` 2, `library_tables` 2, `the_runtime_works_on_a_stack_of_its_own` 2 and `a_table_stores_untyped_json_alike_on_both_engines` 2; `corvid-codegen-cl --lib` 88; `cargo check --workspace --all-targets` with no warning; `scripts/launch_check.py --on-a-pull-request`.

**Not run:** PostgreSQL, since no database was available here (the check is the runtime's, already held on PostgreSQL by the built server's tests), and Windows.
