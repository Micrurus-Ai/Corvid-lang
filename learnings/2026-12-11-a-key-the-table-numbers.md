# 2026-12-11: a key the table numbers

Mark a table's key `numbered` and the table gives each new row the next number. Add a row with `add`, leaving the number out:

```corvid
database board:
    engine: sqlite
    location: "board.sqlite"

table Card in board:
    key id: Int numbered
    title: String
    column: String

agent add_card(title: String) -> String:
    card = Card.add(title, "To do")
    return "Card " + card.id.to_string() + " added"
```

- `Card.add(...)` takes the other fields in the order declared and returns the stored row.
- A number is never given twice, not after a delete and not to two requests at once. Numbers may skip.
- With no `unique` rule on the table, `add` gives you the row. With one, it gives a `Result` whose only conflict is `Taken(holder)`.
- On a numbered table you add rows; `Card.insert(row)` is a compile error that says so.
- This replaces `Card.all().count() + 1` and `max(id) + 1`, which give a used number after a delete or to two requests at once.

Not yet, each refused by name: PostgreSQL, a table with sealed columns, making a table that already exists numbered, and bringing rows in with their old numbers. SQLite on the interpreter, as all tables are today.

More in the [tables reference](../docs/reference/tables.md#a-key-the-table-numbers).
