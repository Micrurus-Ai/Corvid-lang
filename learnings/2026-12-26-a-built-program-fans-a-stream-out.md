# A built program fans a stream out

`split_by`, `merge` and `ordered_by` now run in a program built with `corvid build`, with the same groups and the same order as `corvid run`:

```corvid
agent by_kind() -> Stream<Event>:
    groups = source().split_by("kind")
    return merge(groups).ordered_by("fair_round_robin")
```

- Groups are told apart by `==`, so `0.0` and `-0.0` are one group.
- `ordered_by("sorted")` sorts as `list.sort()` does.
- Each one reads its streams to their end before it hands over the first item.
- A stream that fails while it is read fails the call, and a `try` around it catches the failure.

One thing still runs only on the interpreter: under a `try`, a built program refuses a streaming agent that yields a call that can fail, as in `yield lookup(x)`. Write `n = lookup(x)`, then `yield n`.
