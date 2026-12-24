# A whole number takes a leading plus

An `Int` sent as text now takes one leading `+`, as a `Float` does:

```corvid
type Count:
    n: Int

server lab:
    route GET "/count" query Count -> json Int:
        return query.n
```

`GET /count?n=%2B7` answers `7`, on `corvid serve` and a built server alike. The same holds for a form's field, a path segment such as `/counts/+7`, and `corvid act tally --n +7`. It used to be refused with "Write a whole number.".

In a form or a query the sign is written `%2B`, as a browser writes it, because a bare `+` there is a space. A second sign (`++7`, `+-7`) is still refused. A JSON body is unchanged: JSON has no leading `+`.

Why: [the proposal](../docs/proposals/text-never-reads-as-nan-or-infinity.md), section "A leading `+`".
