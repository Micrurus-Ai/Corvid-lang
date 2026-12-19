# A built program writes and reads maps keyed by a decimal or a time as JSON

A program built with `corvid build` can now send and receive a `Map<Decimal, V>`, or a map keyed by a `Duration`, `Instant` or other time value, as JSON: as an agent's answer, a route's body, or through `to_json` and `from_json`. Before, it held such a map but refused to write it out or read it in.

The map travels as an array of `[key, value]` pairs, each key in its exact text, the same as on `corvid run`:

```corvid
agent main() -> Map<Decimal, Duration>:
    waits: Map<Decimal, Duration> = {1.50: 90 seconds}
    waits[2.0] = 2 minutes
    waits[1.5] = 30 seconds
    return waits
```

answers `[["1.50","PT30S"],["2.0","PT2M"]]` on both: `1.5` is the same key as `1.50`, which keeps the text it was first written with.
