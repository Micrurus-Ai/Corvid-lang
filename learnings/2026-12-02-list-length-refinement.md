# 2026-12-02: A list parameter can say how many items it holds

`len_between(min, max)` now works on a `List` as well as a `String`:

```corvid
@budget($1.00)
agent notify_all(names: List<String> where len_between(1, 3)) -> String:
    sent = ""
    for name in names:
        sent = notify(name)
    return sent
```

- `@budget` now bounds a loop or fan-out over the list at the refinement's maximum. Without a refinement, such a loop has no bound and the budget cannot pass it.
- A call with a list outside the range stops when it starts, the same way in interpreted and native builds: `` `names` is a list of 4 items, outside `len_between(1, 3)` ``.
