# A built server's actions carry untyped JSON

An action that takes or answers a `JsonValue`, alone or in a record, now builds as a server and answers as `corvid serve` does. The JSON passes through as it came. A form cannot carry untyped JSON, so both servers answer such a form `415` and say to send JSON.

```corvid
action file_order(order: JsonValue, note: String) -> JsonValue requires anyone:
    return order
```

A table column of a `JsonValue` is still refused by a built program, by name.
