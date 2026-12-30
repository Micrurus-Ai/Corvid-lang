# A built program stores untyped JSON in a table

A table column of a `JsonValue` now builds, and a built program stores and reads it as `corvid run` and `corvid serve` do. The database holds the same text whichever engine wrote the row.

```corvid
table Event in store:
    key id: Int numbered
    payload: JsonValue
```

`value.to_json()` on a `JsonValue` also builds now, and writes the JSON it holds.
