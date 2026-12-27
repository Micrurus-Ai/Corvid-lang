# A call to an MCP server the project does not declare is refused when checked

When a `corvid.toml` is found, a call to `mcp_call` that names a server the file does not declare is refused by `corvid check`, and so by `corvid run`, `corvid serve` and `corvid build`, which check first:

```corvid
import "std:mcp" use mcp_call

public agent list_notes() -> Result<String, String>:
    return mcp_call("noets", "list", "{}")
```

```toml
[mcp.servers.notes]
url = "https://mcp.example.com/notes"
```

gives error E0290 at `"noets"`: "this calls the MCP server `noets`, which `.../corvid.toml` does not declare, so the call would answer "not configured" every time it runs; it declares `notes`". The help names a declared server close to the one written ("if you meant `notes`, write that name") and the two ways to declare one: `corvid add mcp noets --url <address>` (or `--cmd <program>`), or `[mcp.servers.noets]` with a `url` or `command` line under it.

The refusal is shown in the file the call is written in, also in a module the program imports, such as one `corvid add mcp` generated. Before, the program checked clean and the call answered "not configured" each time it ran.

Two cases stay a run-time answer, an `Err` saying the server is not configured:

- a server named when the program runs, `mcp_call(name, ...)`;
- source checked with no `corvid.toml`: the REPL, the playground, a file outside any project.

The list of declared servers is the one the runtime reads: the `[mcp.servers.*]` table of `corvid.toml`.
