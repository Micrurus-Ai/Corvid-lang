# A sorted stream sorts by value

`ordered_by("sorted")`, on one stream or on `merge(...)`, puts elements in the order `list.sort()` would: numbers by their value, text by its bytes.

```corvid
agent morning() -> Stream<Float>:
    yield 9.0
    yield 2.5

agent evening() -> Stream<Float>:
    yield 10.0

agent levels() -> Stream<Float>:
    return merge([morning(), evening()]).ordered_by("sorted")
```

`levels` gives `2.5`, `9.0`, `10.0`. Before this, the interpreter compared a text of each value, so `10.0` came first, and a stream of `Int`s put `10` before `9`.

A stream of records is refused before the program runs: a record has no order, just as `list.sort()` refuses a list of them. Use `"fifo"` or `"fair_round_robin"` to merge records. Before this, such a stream was sorted by a text of its fields, which put a record with `n: 10` before one with `n: 9`.

`merge` and `ordered_by` run on the interpreter. A built program refuses them by name; the native side is still to come.
