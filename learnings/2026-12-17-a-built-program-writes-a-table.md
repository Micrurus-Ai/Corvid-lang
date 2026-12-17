# A built program writes a table's row

2026-12-17

`corvid build` now builds a program that writes a table one row at a time, with `insert`, `add`, `save` and `delete`, and `corvid run` runs it as native code. Each conflict comes back as the same value the interpreter gives.

```corvid
agent added(title: String, points: Int) -> String:
    return match Card.add(title, points):
        Ok(card) -> "card " + card.id.to_string()
        Err(Taken(holder)) -> "taken by card " + holder.id.to_string()
```

- `insert` answers `Taken`; `save` and `delete` answer `Changed` or `Deleted`, and `Taken` on a table with a `unique` rule.
- A value outside its field's rule (`points: Int where between(0, 10)`) stops `add` before the row is written, with the same message on both tiers.
- Still on the interpreter, refused by name: queries, `atomic:`, and a table operation in a library, a built server or a job runner. A `try` around a table operation runs natively (see `2026-12-17-try-catches-a-failing-table.md`).
