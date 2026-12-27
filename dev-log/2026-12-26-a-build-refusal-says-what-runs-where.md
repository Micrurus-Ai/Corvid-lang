# A build refusal names the module and what runs it

Three `corvid build` messages the interop audit (#1410) found misleading are fixed, and two connector refusals that had no test have one.

## The standard library, by module

A program calling `io_read_text` was refused as if it were a tool of the program's own: "pass `--with-tools-lib <path>` pointing at your compiled `#[tool]` staticlib". That cannot help. `std:io` is built into Corvid and runs on the interpreter only. The build check knew `std:json` by a hand list of names; every other standard tool the runtime does not run for native code fell through to the advice for the program's own tools.

Now one rule covers every standard module. Which module declares a tool is read from the standard library itself: `crates/corvid-driver/src/standard_tools.rs` parses the bundled `std/` sources once (the same bytes `import "std:io"` resolves to) and maps each declared `tool` to its module. A tool the runtime implements for native code (`is_native_runtime_tool`: time, random, uuid, secrets, crypto, `mcp_call`) is judged as before. Any other standard tool is refused as `StandardToolNotNative { name, module }`, which replaced `JsonSurfaceNotNative`. `std:json` keeps its two existing sentences; the others read:

> program calls `io_read_text` from std:io, which runs on the interpreter only - `corvid run` and `corvid serve` run it; a built program cannot read or write files yet

`std:db` names the native alternative, a declared `table` on SQLite and PostgreSQL. `std:path`, `std:cache`, `std:rag` and `std:browser` say "a built program cannot call it yet". A test lists the modules a build refuses today (browser, cache, db, io, json, path, rag), so a module that becomes native leaves the list on purpose.

The name is the key because the interpreter runs a standard tool by its name, so a tool with a standard name runs as the standard one wherever it is declared.

## Before a `match` is judged

`db_open` and `json_parse` answer `Result<DbHandle, String>` and `Result<JsonValue, String>`. A program that matched on the answer was refused as "a `match` on `Result<DbHandle, String>`, a value native code does not lay out yet", because the scan reached the `match` before the call. The scan now walks every agent for a call to a standard tool native code does not run before anything else, and places the refusal at that call. A connector operation is never taken for a standard tool, even under the same name.

## `--target`

`corvid build --target=<unknown>` listed `python` (default), which was retired, and left out `jobs`. The targets are now one table, `crates/corvid-cli/src/build_cmd/target.rs`: `--target` is read against it, its first entry is the flag's default, and the refusal lists it: "unknown target `x`; valid: `native` (default), `jobs`, `server`, `web`, `wasm`, `cdylib`, `staticlib`". `--target python` still gets its own sentence saying the target was retired.

## Connector refusals

`a_multipart_operation_stays_on_the_interpreter` and `a_provider_protocol_operation_stays_on_the_interpreter` in `crates/corvid-driver/tests/native_connectors.rs` hold the two refusals of `connector_native_problem` that had no test. Both refusals already existed and were right; these tests passed when written.

## Tested

See the pull request for the test result lines.

## Not tested

- The full `corvid-driver` and `corvid-cli` suites were not run locally; CI runs them (`full-ci`).
- The `std:io` row of `docs/reference/what-works-today.md` is not changed here: #1410, which adds it, was not merged when this was written.

## Found on the way

- The json branch was name-based in the build check (`corvid_vm::interp::is_stdlib_json_tool`), a second list beside `std/json.cor`. The build check no longer reads it; the interpreter still dispatches by it.
