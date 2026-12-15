# 2026-12-15: a bad `limit` on the activity feed is refused as JSON

`GET /__activity?limit=many` under `corvid serve` now answers

```
400 {"error":"invalid_query","detail":"query param `limit`: `many` is not a whole number"}
```

Before, it was a plain-text 400. Every other answer of the feed is unchanged. A client that read the old text must read the JSON body instead.
