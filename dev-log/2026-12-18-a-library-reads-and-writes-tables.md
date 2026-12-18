### A compiled library reads and writes a table's rows

`corvid build --target=cdylib` used to refuse a table operation by name. Now a library runs `get`, `insert`, `add`, `save` and `delete` as the interpreter does. With the job runner the same day, every native target runs table operations. This is slice 7b of [tables in native code](../docs/proposals/tables-in-native-code.md). It is folded into the job runner's pull request, because both lift the same refusal.

**Changed.**
- `library_declare.rs`: `corvid_library_declare`, the one function a library's runtime calls before it starts, now registers the program's tables beside its models, `traces:` and model imports. A built program does the same in its `main`.
- `lowering.rs`: a target runs table operations when its tables are registered before its runtime starts. That is a built program, a built server and a job runner in their `main`, and a library in `corvid_library_declare`. Any other build combination refuses by name, saying why.
- The refusal's words in `table_call.rs` now say what the build lacks and where table operations run.

**Failure.** A failing operation is a carried failure (the proposal's question 3), so it returns to the host as the call's `RuntimeError` status with the interpreter's words. The host keeps running. No new mechanism was needed: it is the path a failing model call already takes.

**The three tiers.** A library is how a Corvid backend is used from another program. Its rows are the same rows a page served by `corvid serve` reads, so a host written in C, Rust or Python writes through the same declarations, refinements and conflicts as the interface and an assistant.

**Tested.**
- `library_tables.rs::a_library_reads_and_writes_rows_as_the_interpreter_does`: the same five calls, through `corvid_call_agent` and on the interpreter, each on its own migrated SQLite database. A row added, a second, a `unique` value taken, a row read back with its revision, a row that is not there. Every answer is equal.
- `library_tables.rs::a_library_whose_table_is_missing_returns_the_failure_to_its_host`: on an unmigrated database the interpreter fails with "table `Note` does not exist in its database yet". The library returns `RuntimeError` with those words twice, the host keeps running, and once the host creates the table the same call answers `"note 1 milk"`.
- Without the change the library does not build, and the first test fails on the old refusal.
- `corvid-codegen-cl` unit tests (71).

**Not tested.**
- PostgreSQL. The test runs on SQLite.
- `--target=staticlib`, which takes the same library path, linked into a host.
- A host other than Rust's `libloading`. The C interface is the same one the generated bindings call.

**Also held, in the same pull request.** The roadmap listed one more gap: a built server answering 500 with the public failure text when a route's table operation fails. Checking showed it was already built, because an uncaught failure in a route's run is answered as `handler_failed`. It had no test. `built_server_tables.rs::a_route_whose_table_fails_is_answered_as_corvid_serve_answers_it` drops the table under both running servers. A read and a write each get `500 {"error": "handler_failed", "detail": "the request handler failed; the server log has the details"}` from both, and the database's own words stay in the log.
