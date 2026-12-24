# See what an assistant did, and what it said

`ui.activity_history("What was done")` puts a signed-in person's record on a page: who asked for each action, its inputs, its cost and its result. A call an assistant is waiting to make is confirmed or declined there.

An assistant can say why it calls an action, in the call's `_meta`. With the official MCP client for Python:

```python
await app.call_tool("watch_company", {...}, meta={"reason": "It rose on each of the last five days."})
```

The page shows it as "The assistant said", in quotes. It is the assistant's claim: nothing checks it, and nothing is decided by it.

[examples/market_watchlist](../examples/market_watchlist/README.md) does both.
