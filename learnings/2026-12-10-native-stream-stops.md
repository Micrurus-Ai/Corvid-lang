# 2026-12-10: a built server's stream says which limit stopped it

A stream route in the server `corvid build --target=server` produces now ends with the same `failed` event as under `corvid serve`. When the stream stops because it reached a limit the program declared, the event names the limit:

```
event: failed
data: {"error":"budget_exceeded","detail":"the stream reached its declared $0.5000 budget"}
```

The codes are `budget_exceeded` for an `@budget`, `token_limit_exceeded` and `confidence_below_floor` for a streamed prompt's `with max_tokens` and `with min_confidence`, and `handler_timeout` for a `try ... timeout`. Stream routes that can reach one of these limits used to be refused at build; they now build and run.
