# The interop pages say what runs, on each engine

Docs only. An audit of `main` found the pages about working with other languages and services behind what runs.

## What changed

- `docs/reference/what-works-today.md`: eight rows, each naming tests that exist on `main`:
  - calling an outside HTTP API through a `connector`: everything on the interpreter; a request with one answer, `Response<T>` included, in a built program, which refuses streams, file and multipart bodies, `circuit_breaker` connectors, provider protocols and mock mode by name;
  - calling MCP servers (`mcp_call` and the modules `corvid add mcp` writes), on both engines;
  - calling Corvid from C (`pub extern "c"`, `--target=cdylib --header`);
  - tools written in Rust, linked with `--with-tools-cdylib` or `--with-tools-lib`;
  - two "Not yet" rows: importing a C header, and calling TypeScript, JavaScript or npm, each pointing at its item in the backend roadmap;
  - the OpenAPI document both servers answer;
  - `std:io`, a SQLite database opened by hand with `std:db`, and `std:json`'s `JsonValue`: interpreter only.
- `docs/reference/stdlib/mcp.md`: "Non-scope (v1)" said serving over MCP, typed imports and tool discovery were not built. All three run. The page now says how `corvid add mcp` writes a typed function for each tool, that an action with `assistants:` is answered at `POST /mcp` on both servers, and that `corvid mcp serve` runs the compiler for a coding assistant. What stays out: resources and prompts, server-sent events, and asking a server for its tools at compile time. It also says `T.from_json` builds natively where `std:json`'s accessors do not.
- `docs/reference/stdlib/http.md`: a section "In a built program" with the limits above.
- `docs/guides/ffi-python.md`: no longer names "Python source generation", a build target that was retired. It says a build refuses `import python` and what to do instead.
- `docs/reference/invention-catalog.md`: `corvid add mcp` no longer writes arguments with the JSON builder (since market-readiness item 318); it writes a record with `to_json()`.
- `learnings/2026-12-24-a-built-program-says-mcp-runs-on-serve.md`: a line at the top points to the entry that replaced it. The entry itself is kept.

## Decisions

- **Write the `std:io` row as it is, not as it should be.** A build of a program that calls `io_read_text` is refused with "pass `--with-tools-lib <path>`", which cannot help: `io_read_text` is the runtime's own tool, not one of the program's. The row says the advice does not help, so a reader is not sent the wrong way until the message is fixed.
- **Name roadmap items by their names, not codes,** in the two "Not yet" rows, as the reader pages require.
- **Tools in Rust, not "C or Rust".** The tests link a Rust library. A C function of the same name and ABI would be loaded the same way, but no test shows it, so the row does not say it.

## Found, not fixed here

- A build of a program that calls a `std:io` tool is told to pass `--with-tools-lib`. It should say file reading runs on the interpreter only. Seen with `corvid build` on a three-line program.
- `corvid build --target=<unknown>` lists `python` as the default target, which is retired, and leaves out `jobs` (`crates/corvid-cli/src/build_cmd.rs`).
- A connector operation that sends a file or multipart body, or runs a provider protocol, is refused by a build by name, but no test holds either refusal; the tests hold streams, circuit breakers and mock mode.
- A build of a program that opens a database with `std:db` or parses with `json_parse` is refused because the `match` on its `Result` has no native layout; the refusal names `DbHandle` or `JsonValue` but not the module, and not what builds instead.

## Tested

- Every test the new rows name was found with `git grep -n "fn <name>" origin/main -- crates`.
- `python3 scripts/launch_check.py --on-a-pull-request`: every gate passes; 43 rows of what works today name tests that exist, 3 are marked not built.
- The changed reader pages were read by a Python copy of the rule in `messages_name_no_internal_tasks.rs` (no task codes on a reader page): nothing found. The Rust test itself was not run.
- The refusals above were seen by building small programs with a `corvid` built on 2026-12-26.

## Not tested

- No Rust test was run: the change is to Markdown only, and no code block was added or changed.
