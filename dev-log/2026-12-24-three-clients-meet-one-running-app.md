# Three clients meet one running app

[Proposal](../docs/proposals/one-app-for-every-language-and-agent.md), slice 5. Part of issue 1235.

## What it is

One test starts the market watchlist and has a Python script, a TypeScript program and an assistant use it. Until now that was done by hand.

- The script adds one company and the program another. Each is then refused the other's, by the same rule in the same words.
- The assistant holds a grant. It reviews a company, asks to watch it and gives a reason. The company is not on the page until the person confirms.
- The person's record says an assistant asked, what it said, and that the run cost nothing.

The app's page now shows that record, with `ui.activity_history`.

## Decisions

- **The assistant is a script with no model.** `clients/assistant.py` uses the official MCP client and a grant, so the test needs no key and gives the same answer each time. The README says it is a stand-in.
- **The reason is sent in `_meta.reason`**, the place [#1260](../docs/proposals/an-assistants-reason-is-shown.md) gave it.
- **The TypeScript runs as JavaScript in Node.** The test compiles `clients/watch.ts` and `@corvid/client`, and sends the cookies itself, as Node keeps none.
- **A third made-up company, Initech,** so each client has one of its own to add.

## Tested

- `market_watchlist`, three tests, on Windows.

## Not tested

- A desktop AI app, and an assistant with a model.
- A browser: that the page draws the record. The test reads the record the page reads.
- macOS, and Linux until this change's own CI run.
