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

- Found while answering the serve side's review: a built server decided an approval the runtime
  asks for itself (an untrusted MCP call) with the program's own approver, the terminal. In a
  route runner, standard input is the request's body, and the approval card was printed into the
  HTTP answer. `corvid serve` decides every approval in a request with the request's approver.
  The built program's runtime approver (`approval_exports::RunApprover`) now makes that same
  choice (`chosen_for_this_run`), which the `approve` statement shares.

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
- `a_route_calls_mcp_servers_alike_on_both_servers`: a route on `corvid serve` and on a built
  server calls a trusted and an untrusted server, with a request body that would approve anything a
  terminal approver read. Both give the same 200 answer, the untrusted call is refused with the
  same sentence, and the untrusted server is never contacted. With the approver fix removed, the
  built server's answer held the terminal's approval card, so the test fails.
- `a_built_program_whose_configuration_cannot_be_read_stops_by_name`.
- The built server approval tests: `native_routes` (30), `an_approval_holds_an_upload_by_its_checksum`,
  `several_approvals_in_one_request`, `a_route_and_an_approval_refuse_alike`,
  `a_request_asked_twice_waits_once`, `declared_approval_risk`.
- corvid-driver library tests (303), `native_runtime_tools` and `native_secrets`, the runtime's
  `mcp_integration` (3), corvid-runtime library tests (984), corvid-codegen-cl library tests (74),
  `cargo check --workspace --all-targets`.

## Not tested

- A missing configuration is not refused: like `corvid run` and `corvid serve` with no
  `corvid.toml`, the program declares no servers, and each `mcp_call` is an `Err` naming the
  `[mcp.servers.<name>]` to add. Refusing only on a built program would make the engines differ.
- A stdio server (`command`) from a built program. It uses the same runtime client the
  interpreter's stdio tests cover, but no native test spawns one.
- An untrusted MCP call in a route behind `@approval` with a signed-in caller, which queues on
  both servers. Only the refusal of a route without `@approval` is compared.
- Replay of a built program's MCP call.
