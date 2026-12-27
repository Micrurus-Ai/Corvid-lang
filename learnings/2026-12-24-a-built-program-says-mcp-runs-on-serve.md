> **No longer true:** a built program calls MCP servers since #1246. See [A built program calls MCP servers](2026-12-24-a-built-program-calls-mcp-servers.md).

# Building a program that calls an MCP server says what runs it

`corvid build` cannot compile a call to `std:mcp`'s `mcp_call` yet, and refuses it. The refusal used to suggest passing a tools library, which does not help. It now says native code cannot call MCP servers yet, and that `corvid serve` or `corvid run --target interp` runs the program. Native MCP calls are planned.
