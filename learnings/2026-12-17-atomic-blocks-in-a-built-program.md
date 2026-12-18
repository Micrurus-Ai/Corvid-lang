# A built program runs `atomic:` blocks

2026-12-17

`corvid build` now builds an `atomic:` block, and the built program runs it as `corvid run` does.

```corvid
agent add_planned(tasks: List<NewCard>) -> List<Card>:
    added: List<Card> = []
    atomic:
        for task in tasks:
            added.append(Card.add(task.title, task.label, task.points, "", Planned, 0))
    return added
```

- Before, `corvid build` refused every program with an `atomic:` block.
- The block's writes commit together when it reaches its end.
- A `?` that leaves the block undoes its writes, and so does a failure that stops the run.
- The trace records the block's `begin` and its `commit` or `rollback`, under the same names on both.
- `?` on a write (`Ledger.insert(row)?`) now builds inside a function that answers any `Conflict` of the same row, as `corvid run` already allowed.
