# A call to an MCP server the project does not declare is refused when checked

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What stopped compiling

A call to `mcp_call` that names its server with a literal the project's `corvid.toml` does not declare no longer compiles:

```corvid
import "std:mcp" use mcp_call

agent list_notes() -> Result<String, String>:
    return mcp_call("noets", "list", "{}")
```

with a `corvid.toml` that declares only `[mcp.servers.notes]`. It is error E0290: "this calls the MCP server `noets`, which `<project>/corvid.toml` does not declare, so the call would answer "not configured" every time it runs; it declares `notes`". The help says "if you meant `notes`, write that name" when a declared name is close, and gives the `corvid add mcp noets --url <address>` line and the `[mcp.servers.noets]` entry. The refusal is shown in the file where the call is written, also when that is a module the program imports, such as one `corvid add mcp` wrote.

Before, the program checked clean, and the call answered `Err("MCP server `noets` is not configured ...")` each time it ran, on the interpreter and in a built program alike.

## Who is affected

A program with such a call never reached the server: every run of the call was the same `Err`. Under [what may change, and how you will be told](../stability.md), a new refusal of something that was a mistake all along is a fix, not a breaking change, and it is listed here.

## What to do

Correct the name to a server `corvid.toml` declares, or declare the server: `corvid add mcp <name> --url <address>` (or `--cmd <program>`), or add `[mcp.servers.<name>]` with a `url = "..."` or `command = [...]` line to `corvid.toml`.

## What did not change

- A server named when the program runs, `mcp_call(name, ...)`, is still told at run time: which name it is cannot be known when checking.
- Source checked with no `corvid.toml` (the REPL, the playground, a file outside any project) is not refused: there is no project to say what it declares, and a built program can be given its configuration when it runs. The call is an `Err` at run time, as before.
