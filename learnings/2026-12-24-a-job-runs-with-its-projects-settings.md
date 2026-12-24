# A job runs with its project's settings

A job run by `corvid jobs run` or `corvid schedule run` reaches what `corvid.toml` declares, as `corvid run` and `corvid serve` do: its MCP servers, its model catalog, its file root, its HTTP allowlist and its embedder.

A job has no person to ask. A call to an MCP server without `trust = "autonomous"` is refused, with the sentence that names the server; an `approve` is denied. Neither waits on the worker's terminal.

```toml
[mcp.servers.search]
command = ["search-server"]
trust = "autonomous"
```

With that line a job may call `search`. Work that needs a person's yes is an action behind `@approval(...)`, called by that person.
