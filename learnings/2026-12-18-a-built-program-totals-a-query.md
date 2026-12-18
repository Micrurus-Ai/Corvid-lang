# A built program can total a query

2026-12-18

A program built with `corvid build` now answers a query's totals, as it does under `corvid run`:

```corvid
lent = Book.where(fn (b) -> b.lent).count()
value = Book.all().sum(fn (b) -> b.price)
cheapest = Book.all().min(fn (b) -> b.price)
stocked = Book.where(fn (b) -> b.copies > 0).keys()
```

`count`, `sum`, `min`, `max` and `keys` all work. A `Decimal` or `Duration` total is added exactly, and one that grows past its type's range stops the program with the same words as under `corvid run`.

Not yet in a built program: `count_by`, `sum_by` and `by_key`, which answer a map, and `nearest`. `corvid build` names the one your program uses and says to run it with `corvid run --target interp`.
