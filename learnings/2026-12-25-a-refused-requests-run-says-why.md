# A refused request's run says why

When a request's path, query or body is refused with a 400, its run's trace now ends with a `request.refused` event. This holds on `corvid serve` and on a built server:

```json
{"status": 400, "error": "invalid_body"}
```

The event holds only the status and the public error code. It never holds what the request sent, so a refused password or a person's data never reaches a trace.
