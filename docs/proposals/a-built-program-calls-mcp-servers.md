# A built program calls MCP servers

Market-readiness item 306. Today `corvid build` refuses `std:mcp`'s
`mcp_call` by name, and `corvid serve`, `corvid run` and `corvid test` run it.
Under rule 21, a program that uses an MCP server cannot ship as a built
binary or server.

## The design

```corvid
import "std:mcp" use mcp_call

agent main() -> String:
    return match mcp_call("notes", "search", "{\"query\": \"corvid\"}"):
        Ok(text) -> text
        Err(why) -> "refused: " + why
```

```toml
[mcp.servers.notes]
url = "https://mcp.example.com/rpc"
trust = "autonomous"
```

Native code calls `mcp_call` as it calls every tool the runtime implements:
through `corvid_runtime_call`, which runs `Runtime::call_tool`. That is the
interpreter's own call, so a built program gets the same features with no
second copy:

- the same approval gate for an untrusted server;
- the same `tool_call` and `tool_result` trace events;
- the same replay substitution, so a replayed run never contacts a server;
- the same `Err` values for an unknown server, a transport error or a
  denial.

The servers come from `[mcp.servers]` in the configuration the built
program carries: the file `CORVID_CONFIG` names, or else the `corvid.toml`
that `corvid build` places beside the binary. This is the file the model
catalog and the recorded answers already read. A configuration that cannot
be read stops the program at start, by name. One function turns
`[mcp.servers]` into the runtime's server map
(`corvid_runtime::mcp::servers_from_config`), and both `corvid run` and a
built program call it.

**In a served request, approval is the request's approver.** `corvid
serve` decides every approval in a request, an untrusted MCP call
included, with the request's approver: the approval queue for a signed-in
caller of an entry behind `@approval`, and refusal otherwise. A built
server's route runner used that approver only for an `approve` statement.
An approval the runtime asked for itself went to the program's own
approver, which is the terminal. A route runner's standard input is the
request's body, and the terminal approver printed its card into the answer.
The runtime's approver in a built program now makes the same choice the
`approve` statement makes (`approval_exports::chosen_for_this_run`), so no
approval in a served request reaches the terminal or `CORVID_APPROVE_AUTO`.

`trust` is unchanged. A server is approval-gated unless it says
`trust = "autonomous"`. Approval is the safe default, so no hidden
permission is granted.

## Alternatives considered

- **A tools library supplies `mcp_call`.** That would be a second MCP
  client, outside the approval gate and the trace. Refused.
- **The build embeds the server list in the binary.** A server's URL or
  command is deployment configuration, and an operator changes it without
  rebuilding, as they change the model catalog. The carried `corvid.toml` is
  where a built program already reads deployment configuration.

## The three tiers

- Backend: an MCP server's tools reach a built server's routes and jobs
  with the same approval and budget accounting as on `corvid serve`.
- Interface: an untrusted server's call in a request is decided by the
  request's approver, the same on both servers.
- AI: nothing new is exposed. A server's tools are reached only through the
  declared `mcp_call`.

## Stability

A program that used to be refused at build time now builds. Nothing that
ran before changes.

## Slices

- [ ] This change: `mcp_call` becomes a native runtime tool, the carried
  configuration's servers are loaded, and the refusal added for readiness
  345 is removed, because it can no longer be reached. One test runs the same
  program on the interpreter and as a built binary against a local MCP server.
  It covers a trusted call, an untrusted call that is denied without contacting
  the server, and an unknown server, and compares the answers and the tool
  events. A second test runs a route on `corvid serve` and on a built server:
  it calls a trusted and an untrusted server, gets the same answer from both,
  and never reaches the terminal. A third holds that an unreadable
  configuration stops a built program by name.
