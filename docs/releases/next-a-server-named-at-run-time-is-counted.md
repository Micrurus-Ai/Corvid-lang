# A server named at run time is counted

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What is new

- **A call to an MCP server named when the program runs counts as an approval step** whenever `corvid.toml` declares a server it does not trust. `mcp_call(name, ...)` may pick that server, so it may ask a person, as a call that names the server does. An action or route whose only step is such a call can now declare `@approval(...)`; before, that was refused as an approval with nothing to approve (`E0108`). With every declared server trusted, or none declared, nothing changes.
- **An `approve` written in an imported module counts as one written in the entry point's own file.** An action or route that calls into such a module can declare `@approval(...)` for it (before, `E0108`), the step counts toward `reviewers:` (warning `W0102`), and a role it names with `by` is checked like any other.

## What breaks next

- **An action or route with no `@approval` that calls an MCP server named at run time, while `corvid.toml` declares a server it does not trust, is warned** (warning `W0103`, the same warning a call that names an untrusted server already gets). The warning names every untrusted server the call may reach. Nobody can approve such a call, so when it picks an untrusted server it is refused every time. Add `@approval(...)`, or write `trust = "autonomous"` under each of those servers. It will stop compiling after the period in [what may change](../stability.md): two releases and six months.

## What stopped compiling

- **An action or route with no `@approval` that reaches an `approve` written in an imported module** is now refused with `E0108`, as one reaching an `approve` in its own file always was. This is a new refusal of an approval nobody could give (the "New refusals" rule in [what may change](../stability.md)): no reviewer authority or expiry was declared for it. Add `@approval(...)` to the action or route.

## What did not change

- What a program does when it runs. A call to an untrusted server still asks before it is made, whichever way the server is named.
