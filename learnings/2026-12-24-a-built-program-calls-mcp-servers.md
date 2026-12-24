# A built program calls MCP servers

A program that calls an MCP server with `std:mcp`'s `mcp_call` now builds with `corvid build` and runs as a binary or a built server.

The built program reads its servers from `[mcp.servers]` in the `corvid.toml` that `corvid build` places beside it, or from the file `CORVID_CONFIG` names. You can change a server's URL or command there without rebuilding.

The call works as it does under `corvid run`. A server without `trust = "autonomous"` asks for approval before any request is sent. Every call is traced. An unknown server or a denial is an `Err` value.
