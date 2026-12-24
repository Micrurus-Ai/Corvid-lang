# A built program's refusal of an MCP call names what runs it

Readiness 345, filed by the serve side. `corvid build` refuses `std:mcp`'s `mcp_call` (E1001),
which is right, but its advice was the generic tool advice: pass `--with-tools-lib` pointing at
a compiled `#[tool]` staticlib, or let auto-dispatch fall back to the interpreter. Neither helps:
a tools library does not supply `mcp_call`, and a build does not fall back.

## What changed

- New refusal reason `McpCallNotNative`. It says native code cannot call MCP servers yet and that
  `corvid serve` or `corvid run --target interp` runs the program. It applies with or without a
  tools library. Before, passing a tools library sent `mcp_call` to a library that has none.
- `corvid_runtime::runtime::is_mcp_call_tool` is the one test of the name, used by the runtime's
  dispatch and by the build's scan.
- The widening, native MCP calls, is filed as readiness 306.

## Tested

- `an_mcp_call_is_refused_with_advice_that_names_serve_not_a_tools_library` covers both with and
  without a tools library: the reason, words naming `corvid serve`, and no tools-library advice.
  Before the fix, the scan gave `ToolCall` with the tools-library advice.
- corvid-driver library tests (303); `cargo check --workspace --all-targets`.

## Not tested

- The full `corvid build` command line on such a program. The message is the scan's, which the
  build prints unchanged.
