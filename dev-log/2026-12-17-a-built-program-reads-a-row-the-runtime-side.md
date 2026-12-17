### A built program reads a row: the runtime's side

**Why.** Native code refuses every table operation (issue #735), so a program with a table cannot be built, the board included. The proposal "Tables in native code" splits the work: the runtime's entry points here, the code generator's side with the session that owns native code.

**What changed.** `crates/corvid-runtime/src/ffi_bridge/table_exports.rs` adds `corvid_register_tables`, which a built program calls once with its declared tables, and `corvid_table_get`, which reads a row by its key. The read goes through the runtime's own `table_get`, so it is recorded and replayed under the name the interpreter uses, `table:<Table>.get`, and the row crosses as the public JSON the interpreter's conversion reads. The answer is decoded into the operation's result type by one new function beside the one a tool's answer uses. The agreed shapes of all five operations are written into the proposal.

**Refused, as an internal compiler error,** a table native code does not run yet: a grounded table, a sealed column, an embedding. The compiler refuses the same programs by name first (`corvid_ir::table_not_native`, written by the other session); this is the second line. It sees only what a declared table shows, and says so.

**Tested.** Three unit tests against a real SQLite file: a found row is its record's public JSON and a missing one is null; a key of the wrong count or kind is refused; the tables register in order, and each refusal holds. The other session's test, which runs a read on the interpreter and as a built binary against the same rows and compares the answers and the allocations, passes against this branch (6 tests, on SQLite, on macOS); it lands with the code generator's side.

**Not tested here.** The entry points called from native code (the other session's test above is that proof). Postgres. A key of several columns.

**Both tiers.** This is the native half's runtime part; the interpreter already reads rows. The feature is done when the code generator's side is on main too.
