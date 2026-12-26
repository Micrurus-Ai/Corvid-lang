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

A streaming agent may yield a call that can fail, as in `yield lookup(x)`, and a `try` around the loop that reads its stream catches the failure, in a built program as on `corvid run`.
