# `corvid build` holds maps keyed by an `Int` or a `Bool`

A program built with `corvid build` can now use `Map<Int, V>` and `Map<Bool, V>`, as `corvid run` always could. That includes a query's grouped totals by a number or a truth value:

```corvid
agent busiest_hours() -> Map<Int, Int>:
    return Visit.count_by(fn (v) -> v.hour)
```

Such a map is written out as JSON as an array of `[key, value]` pairs, the same on both.

A map keyed by a `Float` is still refused by `corvid build`, by name. A map keyed by a decimal or a time is written out and read in as its pairs too (see [decimal- and time-keyed maps travel as JSON](2026-12-19-decimal-and-time-keyed-maps-as-json.md)).
