# A built program can query a table

2026-12-18

A program built with `corvid build` now runs a query of a table's rows, as it does under `corvid run`:

```corvid
held = Book.where(fn (b) -> Hold.where(fn (h) -> h.active).keys().contains(b.id))
cheap = Book.where(fn (b) -> b.price < 9.00 and b.due == None).order_by(fn (b) -> b.title).descending().take(10)
```

Every condition a query runs in the database works: comparisons, `and`, `or`, `not`, `contains`, `starts_with` and `ends_with` on text, `== None`, a list's `contains`, and another table's `keys()`. So do `order_by`, `descending` and `take`. A `try` around a query catches a database that fails, as it does under `corvid run`.

Not yet in a built program: a query's totals and groupings (`count`, `sum`, `min`, `max`, `count_by`, `sum_by`, `keys`, `by_key`) and `nearest`. `corvid build` names the one your program uses and says to run it with `corvid run --target interp`.
