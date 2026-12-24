# Market watchlist

A team keeps a list of companies to watch. The app asks an outside tool for recent prices, works out the average and the swing in NumPy, and lets a person, their scripts and their AI assistant add a company to the list. All of them use the same two actions.

The prices are made up and never change, so you need no key and no account.

## Run it

You need Python 3 with NumPy. From the repository root:

```sh
python -m pip install numpy
cd examples/market_watchlist
corvid migrate plan
corvid migrate up
corvid serve --dev-sign-in
```

Open <http://127.0.0.1:8080/>. You are asked to sign in: enter a name and choose **editor**. Add `Acme` with an alert above `130`, and it is on the list. Add it again, and the page says that it is already there.

Development sign-in is for your own computer only. If your system has `python3` and no `python`, change `command` in [corvid.toml](corvid.toml).

## What is in it

| File | What it does |
| --- | --- |
| [src/main.cor](src/main.cor) | The app: its table, its two actions, who may call them, and its page |
| [python/crunch.py](python/crunch.py) | The sums, in NumPy. `import python "../python/crunch"` calls it as a typed function |
| [tools/price_server.py](tools/price_server.py) | The price tool, which stands in for one that someone else runs. It speaks the Model Context Protocol (MCP) |
| [src/mcp/prices.cor](src/mcp/prices.cor) | Typed functions for that tool, written by `corvid add mcp` |
| [clients/](clients/) | A Python script, a TypeScript program and a stand-in for an AI assistant, which use the app |

`corvid.toml` marks the price tool as trusted (`trust = "autonomous"`), so its calls run without asking. Take that line out, and `corvid serve` refuses the call and says why.

## Let an assistant use it

An assistant finds the two actions at `/mcp` and acts for the person who gave it a grant. `review_company` says `assistants: allow`, so it runs at once. `watch_company` says `assistants: confirm`, so the company joins the list only when the person confirms.

[clients/assistant.py](clients/assistant.py) does what an assistant would do, with no model behind it. It needs the official MCP client (`python -m pip install mcp`) and a grant, which a signed-in person makes with [`POST /__delegations`](../../docs/guides/auth.md). It reads its token from `WATCHLIST_GRANT`.

The person sees each call on the page, under **What was done**: who asked, with which inputs, what it cost, and, when the assistant gave one, its reason in its own words. They confirm or decline a waiting one there. This app calls no model, so its cost reads "No cost".

## Rename a field

```sh
python -m pip install mypy pyright
npm install --global typescript
python check_clients.py
```

`check_clients.py` writes the Python and TypeScript clients again and checks every language. Now rename `alert_above` to `alert_over` in `WatchRequest`, and run it again:

1. Corvid names the line in `main.cor` that still uses the old name. No client is written from a program with an error.
2. Change that line to `request.alert_over`, and run it once more. mypy and pyright name two lines of `clients/watch.py`, and `tsc` names two lines of `clients/watch.ts`.

The checkers see the new name only after the clients are written again, so put this command in your build.

## Replay what happened

Each action and page is recorded in `runs/`. A recording replays with the Python code and the price tool gone:

```sh
corvid replay runs/<recording>.jsonl
```

## What it does not do

- It runs under `corvid serve`. A built program refuses `import python` for now.
- Each recording holds one action or one page, not a whole session.

The [tests](../../crates/corvid-cli/tests/market_watchlist.rs) use the app over HTTP, replay every recording on a `corvid` that has no Python, run the script, the TypeScript program and the assistant against one server, and rename the field.
