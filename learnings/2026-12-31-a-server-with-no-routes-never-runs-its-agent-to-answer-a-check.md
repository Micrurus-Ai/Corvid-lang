# A server with no routes never runs its agent to answer a check

A program with no `server` block and no action, built with `corvid build --target=server`, runs its entry agent for each `GET`. Its `/readyz` and `/.well-known/corvid` no longer run that agent: `/readyz` checks the server's stores, and `/.well-known/corvid` serves the program's contract. See [the CLI reference](../docs/reference/cli.md).
