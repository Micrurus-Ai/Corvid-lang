# 2026-12-09: a built server names the run that served each request

When a program declares `traces:`, the server `corvid build --target=server` produces records each request as a run of its own, as `corvid serve` does. The answer names the run in the `Corvid-Run` header, and the run's lineage starts at the route:

```sh
curl -i -X POST 127.0.0.1:8080/cards -d '{"title":"Ship it"}'
# corvid-run: run-1796844004830-0-9f3a1c2e
corvid trace lineage "$TRACE_DIR/run-1796844004830-0-9f3a1c2e.jsonl"   # POST /cards ...
```

A refused request and a failed one carry the header too.

Compiled programs now sweep old traces at most once an hour rather than every time they start.
