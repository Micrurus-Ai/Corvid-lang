# One app that every language and every AI agent uses

Status: agreed, updated 2026-12-24. A first version of the app runs under `corvid serve` on the branch `market-watchlist-example`; it has no tests yet. Each part marked "ran" was run by hand, on Windows with a debug build; no test holds it yet.

## What it shows

A developer rarely starts with only Corvid. They have a Python library they trust, a tool someone else runs, a script, a web page, and now an AI agent. This example is one small Corvid app that uses the first two and serves the other three, through the same declared actions.

The moment to remember: rename one field of an action's input, and Corvid, Python and TypeScript each point at the line that breaks.

## The app

`examples/market_watchlist/`: a person keeps a list of companies to watch. The app reads recent prices from an outside tool, works out the average and the swing in Python, and lets the person, their scripts and their AI agent add a company to the list.

This is the shape, not the finished file:

```corvid-fragment
import "./mcp/prices" as prices

import python "crunch" as crunch effects: unsafe:
    fn summarize(prices: String) -> Summary

type WatchRequest:
    company: String where len_between(1, 80)
    alert_above: Float

action review_company(company: String) -> Result<Summary, String> requires authenticated:
    assistants: allow "Summarize a company's recent prices."
    closes = prices.closing_prices(company, 30)?
    return Ok(crunch.summarize(closes))

action watch_company(request: WatchRequest) -> Watched requires permission("list.edit"):
    assistants: confirm "Start watching a company."
    return Watched(request.company, request.alert_above)
```

The finished app also has a table for the list, a budget, a page, an `identity` block and `traces:`. Narrower effects than `unsafe` are used if the checker accepts them for this module; today `unsafe` gives warning `W0201`.

## What each step proves

| Step | Today | Still needed |
| --- | --- | --- |
| Calls a Python library | Ran: numpy, under `corvid run` and from an action under `corvid serve` | The declared budget |
| Uses an outside MCP tool as a typed function | Ran: `corvid add mcp` against a local server, then a call under `corvid run` and, since #1244, under `corvid serve`, with the server marked trusted. An untrusted server's call is refused there without `@approval`. A test holds the trusted one | |
| Offers its actions to an AI agent | Ran: the official MCP Python client listed the actions, ran an `allow` one, and had a `confirm` one held until the person confirmed it. The person's record shows the cost and the assistant's reason (#1260). A test holds all of it | A desktop AI app |
| Is called from Python and TypeScript | The generated clients type-check against calling code, and a test runs both programs against one server | |
| Catches a rename everywhere | Ran: see below. A test holds it | |
| Replays without Python or the tool | Ran: a `corvid run` that called both, and every recording of the served app, with Python and the tool removed. An action with a `Caller` parameter replays since #1247, not tried in this app. A served recording names its program, so no `--source` is needed (#1251). A test holds it | |

## The rename, as it ran

`alert_above` in `WatchRequest` became `alert_over`.

1. `corvid check` failed at each use in the Corvid program.
2. Python and TypeScript still passed, because their clients had not been generated again. While the Corvid program has errors, the generator refuses to run.
3. With the program fixed and both clients generated again:
   - pyright and mypy failed at the constructor call and at the field read in the Python script;
   - `tsc` failed at the object literal and at the field read in the TypeScript page;
   - mypy and `tsc` suggested the new name.

So the claim is: **one rename, caught in three languages, once the clients are generated again**. The CI test runs the generation step, and the guide says to put it in the build. An AI agent reads the input's shape from `tools/list`, so it is told the new name; nothing "breaks" for it at check time, and the demo does not say it does.

**Found on the way:** both checkers reported errors inside the generated `models.py` before any rename: 9 each on this small app, and 25 from `mypy --strict`. pyright only reports on files it is given, so a run over the calling script alone hid its errors. Fixed by #1239, which holds both checkers in CI.

## What the demo does not claim

- **A native build.** `import python` runs on the interpreter only. A built program refuses it by name, so this app runs under `corvid serve`. That is a step, not the design: a built program calling the same Python module is "Python interoperability on every target" (B02) in the [ordered tasks](../backend-ai-roadmap.md#ordered-tasks), done when one test runs the same program on both and compares them.
- **Replay of a whole session.** Each action has its own recording. The claim is "every action the agent took replays".
- **Why the agent acted.** The person's record shows the reason the assistant gave, as its own words. Nothing checks that it is true, and nothing is decided by it.

## Slices

1. Done: the generated Python client passes mypy, held by a test.
2. Done: the app, its page and its recorded data, running with no key and no network once installed.
3. Done: the rename test in CI: generate, rename, generate, and compare the lines each checker names. It has a CI job of its own, and a missing checker fails it. This is most of item 57 on the [market-readiness list](../launch/market-readiness.md), "Rename safety across tiers".
4. Done: the replay test in CI: record with Python and the tool, replay with both removed, and check that a live run in the same place fails. The replay runs with no Python on its `PATH` and without the Python plugin, and the test first checks that no `python` can be found there. A CI machine comes with a Python of its own, so leaving out the setup step is not enough.
5. Done: the Python script, the TypeScript program and the assistant against one running server, in CI.
6. Done: the [guide](../guides/other-languages.md) and the rows in [what works today](../reference/what-works-today.md). The catalog entry, proof row and tour are those of "One Action for People and Assistants", which this app puts to use.

The changes to `corvid serve` this depended on are done: loading the MCP servers named in `corvid.toml`, replaying an action with a `Caller` parameter, naming the program in a served trace, and the cost and reason on an activity entry.

## Cut if not ready

- A desktop AI app: the demo shows the official MCP client.

## Alternatives considered

- **A help desk or a task board.** The README and the starters already use both; a new subject shows the parts are general.
- **Showing the rename without generating the clients again.** It would need the checkers to read Corvid source. Generating is one command and is what a build runs.
