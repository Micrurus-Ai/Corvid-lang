# An untrusted MCP call is an approval step

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What is new

- **A call to an MCP server that `corvid.toml` does not trust is an approval step.** An action or route whose only approval is such a call can declare `@approval(...)`, with no `approve` of its own, and the reviewer decides once. The checker reads `[mcp.servers.*]` the same way the runtime does. A call to a confidence-gated tool is a step the same way.
- **Warning `W0102` counts these steps.** An `approve` and an untrusted MCP call in one request are two steps, so `@approval` must say `reviewers:`.

## What breaks next

- **An action or route with no `@approval` that calls an untrusted MCP server is warned** (warning `W0103`). Nobody can approve the call, so it is refused every time it runs. Add `@approval(...)` to it, or write `trust = "autonomous"` under the server in `corvid.toml`. `corvid upgrade check` lists the warning. It will stop compiling after the period in [what may change](../stability.md): two releases and six months.

## What did not change

- What a program does when it runs. A call to an untrusted server still asks before it is made; one with nobody to ask is still refused, with the same sentence.
- A server `corvid.toml` does not declare, or a program with no `corvid.toml`: the call answers that the server is not configured, and the checker says nothing about it.
