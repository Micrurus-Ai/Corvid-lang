# A watchlist every language and an assistant use

[Proposal](../docs/proposals/one-app-for-every-language-and-agent.md), slices 2 to 5. Part of issue 1235.

## What it is

`examples/market_watchlist` calls NumPy and an outside MCP tool, and gives a person, a Python script, a TypeScript program and an assistant the same two actions. `check_clients.py` writes both clients again and runs mypy, pyright and `tsc`.

## Decisions

- **The price tool is a small Python file with made-up prices.** The answers never change, so the example needs no key or network. It is marked trusted, in `corvid.toml`, and the README says what changes without that.
- **The clients are not committed.** `check_clients.py` writes them, so none can be out of date in the repository.
- **The page needs a sign-in.** It is a team's list.
- **No new catalog entry.** The app puts shipped features together; the entry "One Action for People and Assistants" now points at it.
- **The replay runs where there is no Python.** The test copies `corvid` away from its plugin and gives it an empty `PATH`, then shows that a program calling Python fails there, before it replays anything.

## Found on the way

- The generated TypeScript client throws where the action's type says `err` (readiness item 267). `clients/watch.ts` says so.
- The generated Python client takes a person's session and not a grant's token, so a script holds everything the person may do.

## Tested

- `market_watchlist`, two tests, on Windows: the app over HTTP and every recording replayed with no Python; the rename, line by line, in three languages.
- By hand: `clients/watch.py`, `clients/watch.ts` and the official MCP client against one running server, with the assistant's `watch_company` held until the person confirmed it.

## Not tested

- The two client programs and the assistant against a running server, by a machine.
- A desktop AI app.
- macOS, and Linux until this change's own CI run.
