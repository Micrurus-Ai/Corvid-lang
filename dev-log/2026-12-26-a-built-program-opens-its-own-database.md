# A built program opens its own database

Readiness 378. Proposal: [`docs/proposals/a-built-program-opens-its-own-database.md`](../docs/proposals/a-built-program-opens-its-own-database.md), slice 1.

## What changed

`std:db`'s `db_open`, `db_execute` and `db_query` now run in a built program. Before, `corvid build` refused a program that called one.

- **A handle in native code.** A `DbHandle` is a reference-counted object of its own C type, `corvid_typeinfo_DbHandle`, whose payload boxes the interpreter's own `Arc<DbHandleInner>`, as a native `Secret` and `Tensor` box theirs. `ffi_bridge/db_handle_object.rs` is the only code that opens the box. Code generation treats the type as a counted reference: in locals, parameters, returns, record fields, list items and `Result` payloads. `==` and `!=` ask the runtime whether two handles hold one connection, directly and inside a compared record.
- **One call path.** `corvid_db_call` takes `corvid_runtime_call`'s contract, with the handle passed apart as the runtime's object, never as JSON. It runs `Runtime::db_open_tool`, `db_query_tool` or `db_execute_tool`, the interpreter's own functions. The answer is decoded by the end of `corvid_runtime_call`, moved into `typed_json::write_answer` so both share it. `db_open`'s `Ok` is built around the new handle object (`write_ok_object`); no JSON can decode into a handle.
- **One parameter rule.** The rule that turns a `DbParam` into a bound value moved from `corvid-vm` to `DbValue::from_param` in the runtime. Both engines call it: the interpreter with its value written as JSON, native code with the JSON it already sends.
- **One recorded form.** The handle's trace form was written out by hand in four places, three in the runtime and one in the interpreter. They are now `DbHandleInner::recorded()`. The interpreter's shown text is `DbHandleInner::shown()`. Both texts are unchanged.
- **The gate.** `is_native_runtime_tool` names the three tools. `db_query_rows` stays refused by name: it answers `JsonValue`, which has no native form yet. The refusal test now uses it as its `std:db` example.

## Decisions

- **The handle is an object, not a number in a table.** The connection then lives exactly as long as the program's references to it, and replay's per-handle quarantine keys on the same `Arc` on both engines. The proposal records the alternatives.
- **No native shown text.** A program cannot turn a handle into text (`to_string()` is not a method of `DbHandle`). The only place a handle appears is a run's printed result, which uses the recorded form, not the shown text. So the native export for the shown text was dropped, not kept unused. Native printing of such a result is filed as 388.
- **The interpreter changes were agreed** with the session that owns `corvid-vm`, on two conditions: the shown text and the recorded form stay byte for byte as they were, and a missing root is a loud `Err`, never the working directory.

## Tested

- `a_built_program_opens_its_own_database`, 3 tests, each running the same program on the interpreter and as a built binary:
  - Creating a table, then writing and reading rows with an `Int`, `Float`, `Bool`, `String` and `NULL` parameter. Text that looks like SQL is bound as data. Also covered: a statement SQLite refuses (its words), a path outside the root (refused), `":memory:"`, and handle equality (`true false true`). The full answer is equal on both engines, and nothing is opened outside the root.
  - With no root configured, opening a file is the same `Err` on both engines, naming `[io] root`. `":memory:"` still opens, and no file appears in the project or source folder.
  - Both engines record `db_open` in the same form, byte for byte. Replaying either engine's recording stops at the same step on both engines.
- The full run of the suites this touches is listed in the PR.

## Not tested

- A built server's route that opens a database. It runs the same calls, but no test drives one.
- Windows and Linux; CI runs them.

## Found on the way

- 380: a built program's replay that diverges when its run ends aborts with "fatal runtime error: failed to initiate panic" after Corvid's own message.
- 382: a built program cannot read its database's values (`db_query_rows`, slice 2). This is the narrowing this slice ships.
- 384: an unknown `DbParam` kind binds `NULL` on both engines.
- 386: a program that writes with `std:db` cannot be replayed on either engine.
- 388: a run's result holding a handle is refused by `corvid build`.
