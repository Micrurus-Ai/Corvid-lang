# A built server reads and writes a table

**What.** A built server's route runs `get`, `insert`, `add`, `save` and `delete`. Before it listens, the server checks the program's tables as `corvid serve` does (#730). Slice 7 of [tables in native code](../docs/proposals/tables-in-native-code.md), whose design was written into the proposal before the code.

**How.**
- **The operations.** The code generator lowers a table operation in a route runner as it does in a built program (`tables_run_here`). The runner already registered the tables its operations reach at start, through the same `emit_runtime_start` a built program uses.
- **The check.** The generated server is a standalone crate and cannot ask a database. So it runs its runner once at start with `CORVID_TABLES_CHECK=1` and its own binary's name, the way it already checks sign-in. The runner asks `TablePresence` (the runtime's, which `corvid serve` uses) and exits 1 with the refusal.
- **Which tables.** The driver writes every declared table into the runner's table as `DeclaredTable`s. It computes them with `program_tables`, the function `corvid serve` uses, so both check the same set. That includes a table no operation reaches. `TablePresence::of_tables` is the walk over them, in the runtime.

**Considered.**
- **Have the server link the runtime and ask the database itself.** That would make the standalone server depend on all of `corvid-runtime`. The runner already holds the runtime, and the sign-in check set the pattern.
- **Check only the tables the runner registers.** That set leaves out a declared table no operation reaches, which `corvid serve` checks. So the two servers would start on different databases.

**Tested.**
- `built_server_tables.rs`, 2 tests, both passing:
  - `a_built_server_reads_and_writes_rows_as_corvid_serve_does`: the same five requests to each server, with equal answers.
  - `a_built_server_refuses_to_start_until_its_tables_are_migrated`: `corvid serve`'s three refusals from a built server, each followed by the migration it names and a server that starts and answers.

  On main both fail, since the build refuses a table operation in a built server.
- `cargo check --workspace --all-targets`.

**Not tested.**
- Undoing a built action's writes, and a live page updating after a built server's commit. A built server does not serve undo or live pages yet; each is its own item.
- A database failure after start answering 500: it goes through the outage a built program already has, with no new test here.
- Linux and Windows; CI runs those.
