# A built program retries every kind of write once, and a job's record table is Corvid's own

**What.** Two follow-ups Desktop asked for after #1512, which made a retried durable job write each table row once. #1512 keeps a record of each write in a table of the database, `corvid_job_writes` (`corvid_runtime::tables::JOB_RECORD_TABLE`).

**State:** tests only, both passing. No code needed to change.

**Does anything trip over the record table?**
- *Server start checks.* `corvid serve` and a built server both run their start check through `corvid_runtime::tables::TablePresence`. That check asks only about the tables the program declares, so a table the program does not declare is never asked about.
- *`corvid migrate plan`.* It plans from the source's tables and the migrations already written, not from what the database holds, so it writes nothing for the record table.
- *`corvid migrate up`.* On a database with no history of its own it counts tables to tell a fresh database from an old one. A database whose only table is `corvid_job_writes` cannot arise: a record is written beside a write to one of the program's tables, which a migration made first.

**Tests added.**
- `built_server_tables::a_job_s_record_table_in_the_database_is_corvid_s_own`:
  - both servers start on a migrated database that also holds the record table with a record in it;
  - they answer the same five requests alike;
  - `corvid migrate plan` then writes no migration (the project holds one before and after).
- `a_retried_job_writes_its_row_once::each_kind_of_write_in_a_built_program_is_made_once` covers insert, save, delete, two adds in an atomic block, and a read and a write in an atomic block. For each, as a built program on SQLite:
  - the job fails after its write and runs again;
  - its answer and its tables equal one run's;
  - its record holds each write once.

**Not tested.**
- The built-program test runs on SQLite only. The interpreter's test runs every engine, and the native table path is the same runtime code on PostgreSQL.
- Neither test was seen failing first. Both hold behavior that #1512 already made right; they guard it.

## Tested

- `cargo test -p corvid-cli --test built_server_tables a_job_s_record_table`: 1 passed.
- `cargo test -p corvid-driver --test a_retried_job_writes_its_row_once each_kind_of_write_in_a_built_program`: 1 passed.
