# A library checks its tables at its first call

Readiness 772. Proposal: [a library checks its tables at its first call](../docs/proposals/a-library-checks-its-tables-at-its-first-call.md).

## What changed

- The build writes a library's tables and what its migrations must hold into its `corvid_library_declare`, as it writes them into a built program's `main`. A new runtime call, `corvid_library_start_tables`, keeps them.
- `embedded_start`, which every library call goes through, now asks `ffi_bridge::start_tables::refusal` once its runtime is up, the function a built program, a built server and a job runner ask, until the answer is that the tables are ready. A refusal is the call's failure, and the agent does not run.
- The refusal names the library by its file's name, without a directory or an extension.

## Why this shape

A library has no load hook that runs on every platform and for a static link, and a refusal at load could only end the host. The first call hands it to the host as a typed failure. Asking until ready, rather than once, lets a host migrate without reloading the library; asking stops once ready, so a call costs no extra round trip after that.

## Tested

- `crates/corvid-driver/tests/a_library_checks_its_tables_at_its_first_call.rs`: a missing table and a declaration no migration holds. Each loads the built library in a host, compares its refusal with what `corvid run` says for the same program, and then migrates and calls again. Both tests failed with the runtime change taken out (the calls answered `Ok`) and pass with it.
- `library_tables.rs` now migrates its project and calls from its folder; its comparison with the interpreter still passes. So does `the_runtime_works_on_a_stack_of_its_own.rs`'s library host, which CI found calling from the test crate's folder, where the check rightly found no migrations.
- `cargo check --workspace --all-targets`, `corvid-codegen-cl --lib`, `corvid-runtime --lib`, and the built-program table tests.

## Not tested

- A static library linked into a host: built with the check, but no test links one. Its refusal names the file the runtime finds itself in, which for a static link is the host's.
- PostgreSQL: the library tests run on SQLite; the check is the one the built program's PostgreSQL tests hold.
