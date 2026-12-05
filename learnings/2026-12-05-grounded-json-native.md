# 2026-12-05: a native binary writes grounded values as JSON

`corvid build` now compiles `to_json()` on a value that holds grounded values, and prints such a value when an agent returns it. The form is the one `corvid run` writes:

```json
{"title": {"value": "Q3", "sources": [{"kind": "retrieval", "name": "name_of", "timestamp_ms": 1764892800000}]},
 "total": {"value": 37, "sources": [{"kind": "derived", "name": "add", "timestamp_ms": 0}]}}
```

A value computed by an operator, such as `first + second`, lists the operator as its source (`derived`, `add`). The sources of the operands are kept inside the value and are what a host or a citation check reads; the JSON form does not list them yet.

Reading JSON into a `Grounded<T>` is refused everywhere, and stays so: decoding never invents sources.

Also fixed on the interpreter: `-count` on a grounded number used to fail at run time, and `not found` on a grounded boolean dropped its sources. Both now keep them.
