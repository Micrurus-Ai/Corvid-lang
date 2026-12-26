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

MCP tools return text content. Read structured content with
`T.from_json(text)` into a type you declare, which runs on the
interpreter and in a built program. `std:json`'s `JsonValue`
accessors also read it, on the interpreter only.

## A typed function for each tool

```sh
corvid add mcp search --url https://mcp.example.com/rpc --trusted
```

`corvid add mcp` asks the server for its tools (`tools/list`), adds
`[mcp.servers.search]` to `corvid.toml`, and writes `src/mcp/search.cor`
with one typed function for each tool, built from the server's own
schemas. Each function calls `mcp_call`, so it is governed exactly as
above, and it runs on the interpreter and in a built program. When the
server changes, `corvid mcp regen search` writes the module again.
[Skills, MCP and connectors](../../guides/capabilities.md#mcp--typed-modules-in-one-command)
shows a generated module.

## The other direction: your app as an MCP server

`std:mcp` calls other servers. Your app answers MCP too: an action
with an `assistants:` line is offered to AI assistants at `POST /mcp`,
on `corvid serve` and on a server built with
`corvid build --target=server`, and an action without one is never
shown. A person gives an assistant a grant that says what it may do.
[Let an assistant use your app](../../guides/other-languages.md#let-an-assistant-use-your-app)
and [An assistant acting for a person](../../guides/auth.md#an-assistant-acting-for-a-person)
show how.

`corvid mcp serve` is a third use: it runs the compiler as an MCP
server over standard input, so a coding assistant can read a project's
diagnostics, error codes and actions. It never writes a file, runs a
program or calls a model.

## Not covered

- **Tools only.** `mcp_call` calls a server's tools. MCP resources and
  prompts are not read.
- **One request per call over HTTP.** A `url` server gets one JSON-RPC
  POST per call. An answer streamed as server-sent events is not read.
- **Tools are written into source, not read at compile time.** The
  compiler does not ask a server what tools it has. `corvid add mcp`
  writes them once, and `corvid mcp regen` brings them up to date.
