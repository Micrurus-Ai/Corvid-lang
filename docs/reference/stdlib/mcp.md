# `std.mcp` — MCP client with governance

Consume Model Context Protocol tool servers as governed
Corvid tools through ONE executing surface.

## The surface

```corvid-fragment
import "std:mcp" use mcp_call

found: Result<String, String> = mcp_call("notes", "search", "{\"query\": \"corvid\"}")
```

`mcp_call(server_name, tool_name, args_json) -> Result<String, String>
uses mcp_egress` — calls `tool_name` on the configured server with
a JSON-object argument string and returns the tool's text content.

## Configuration

```toml
[mcp.servers.notes]
command = ["npx", "-y", "@modelcontextprotocol/server-filesystem", "."]

[mcp.servers.search]
url = "https://mcp.example.com/rpc"
trust = "autonomous"
```

Transports: `command` spawns a stdio server (newline-delimited
JSON-RPC; the connection is cached per server and respawned on
failure); `url` makes one JSON-RPC POST per call.

## The governance

- **Untrusted by default.** A server without `trust = "autonomous"`
  routes EVERY call through the runtime approver (interactive
  stdin in `corvid run`) BEFORE any transport I/O. Denial is an
  `Err` value naming the loosening path — a recoverable outcome,
  not a crash.
- **Under `corvid serve`, a person says yes.** Nobody is at the
  server's terminal, so an untrusted server's call asks the
  request's approval. In an action or route declared with
  `@approval(...)`, a signed-in caller's call waits in the approval
  queue as `mcp:<server>:<tool>`, and runs once a reviewer approves
  it on the approvals page. The call is the action's approval step:
  it needs no `approve` of its own. Anywhere else nobody can say yes,
  the call is refused with the sentence above, and `corvid check`
  warns of it (W0103). A trusted server's call runs, as under
  `corvid run`.
- **In a job, nobody says yes.** A job run by `corvid jobs run` or
  `corvid schedule run` has no person to ask, so an untrusted
  server's call is refused with the sentence above, and never waits
  on the worker's terminal. Mark the server `trust = "autonomous"`
  to let jobs call it.
- **One reading of `corvid.toml`.** `corvid run`, `corvid test`,
  `corvid serve` and the job worker read `[mcp.servers.*]` through
  one step, so a server one of them reaches, all of them reach.
- **Traced + replay-quarantined.** `mcp_call` is a standard tool
  dispatch: `tool_call`/`tool_result` events record every call,
  and a replayed run substitutes the recorded result — it never
  contacts a server and never prompts.
- **Budget-visible.** The `mcp_egress` effect row rides the
  ordinary composition into `@budget` and `corvid effects`.
- **A server the project does not declare is refused when checked.**
  When a `corvid.toml` is found and a call names its server with a
  literal the file does not declare, `corvid check` (and so `corvid
  run`, `corvid serve` and `corvid build`) refuses it with E0290,
  naming the server, the file, a declared name it is close to, and the
  `corvid add mcp` line or `[mcp.servers.<name>]` entry to add. A
  server named when the program runs (`mcp_call(name, ...)`), and
  source checked with no `corvid.toml` (the REPL, the playground, a
  file outside any project), are told at run time instead: the call
  is an `Err` saying the server is not configured.
- **Honest failures.** Unknown server, transport errors, JSON-RPC
  errors, tool-side `isError` results, and approval denial are all
  `Err` values.

## Where it runs

`mcp_call` runs on `corvid run`, `corvid serve`, `corvid test`, in a job, and in a
program built with `corvid build`. A built program reads its servers from
the configuration it carries: the file `CORVID_CONFIG` names, or else the
`corvid.toml` that `corvid build` places beside the binary. You change a
server's URL or command there without rebuilding. A built program makes the
same call through the same approval gate, trace and replay as the
interpreter. A configuration file that cannot be read stops the program at
start.

## Decoding structured output

MCP tools return text content; pair with `std/json`'s typed
accessors or `T.from_json(text)` to decode structured payloads.

## Non-scope (v1)

Client only — serving Corvid tools over MCP is post-v1.0. No
compile-time tool introspection (per-tool typed imports); no SSE
server-transport streaming; `tools/list` discovery is a CLI
follow-up.
