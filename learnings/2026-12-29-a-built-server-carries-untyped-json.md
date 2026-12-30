# A built server's routes and jobs carry untyped JSON

A route that answers a `JsonValue`, takes one as its body, or takes or answers a record holding one, now builds as a server (`corvid build --target server`). It answers exactly as `corvid serve` does: the JSON passes through as it came, and a float keeps its decimal point. So does a job whose agent takes or answers one, run by a built job runner (`[jobs] run = "native"`).

```corvid
server shop:
    route POST "/echo" body JsonValue -> json JsonValue:
        return body
```

A built program still refuses an action that takes or answers a `JsonValue`, and a table column of one, by name. `corvid serve` and `corvid run` run both.
