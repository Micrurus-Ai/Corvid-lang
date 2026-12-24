# A built program calls MCP servers

Readiness 306. Proposal: `docs/proposals/a-built-program-calls-mcp-servers.md`.

## What changed

- `mcp_call` is a native runtime tool (`is_native_runtime_tool`). Native code calls it through
  `corvid_runtime_call`, which runs `Runtime::call_tool`. That is the interpreter's own dispatch,
  so the approval gate, trace events, replay substitution and `Err` values are the same, with no
  second copy.
- `corvid_runtime::mcp::servers_from_config` is the one reading of `[mcp.servers]`.
  `corvid_driver::load_mcp_servers` calls it, and so does a built program at start.
- A built program reads its servers from the configuration it carries (`CORVID_CONFIG`, else the
  `corvid.toml` beside the binary), through the same `carried_config` the recorded answers use.
  A file that cannot be read stops the program by name.
- The refusal added for readiness 345 (`McpCallNotNative`) is removed, because it can no longer be
  reached. Its test now holds that `mcp_call` is native, with or without a tools library.

## Decisions

- Servers come from the carried configuration, not from the binary: a server's URL or command is
  deployment configuration, changed without rebuilding, as the model catalog is.
- A tools library supplying `mcp_call` was rejected: a second MCP client, outside the approval gate
  and the trace.

## Tested

- `native_mcp_calls`: one program on the interpreter and as a built binary against a local HTTP
  MCP server. It covers a trusted call that reaches the server, an untrusted call denied by the
  approver with no request made, and an unknown server. Both engines give the same answer and the
  same `tool_call`/`tool_result` events, and the server's hit counts prove what each reached.
- corvid-driver library tests (303), `native_runtime_tools` and `native_secrets`, the runtime's
  `mcp_integration` (3), corvid-runtime library tests (984), corvid-codegen-cl library tests (74),
  `cargo check --workspace --all-targets`.

## Not tested

- A stdio server (`command`) from a built program. It uses the same runtime client the
  interpreter's stdio tests cover, but no native test spawns one.
- An untrusted call that is approved, and an MCP call from a built server's route, where the
  approver is the server's. Each engine uses its own approver, and only the denial is compared.
- Replay of a built program's MCP call.
