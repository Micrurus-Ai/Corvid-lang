# 2026-12-06: `match` on a grounded `Option` with `corvid build`

```corvid
size_text = match row.size:        # Grounded<Option<Int>>
    Some(n) -> describe(n)         # n is a Grounded<Int>, with the row's sources
    None -> "unknown"
```

A built binary now matches on a grounded `Option` directly; you no longer drop its sources first. What `Some(n)` binds carries the option's sources, as on `corvid run`.

Inside `Some(...)` write a name or `_`. A literal or a nested pattern there (`Some(0)`, `Some(Some(x))`) still runs on the interpreter, and `corvid build` says so by name.

`to_json()` on a grounded number also builds now: `{"value": 4, "sources": [...]}`.
