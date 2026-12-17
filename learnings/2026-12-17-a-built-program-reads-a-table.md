# A built program reads a table's row

2026-12-17

`corvid build` now builds a program that reads a row with `get`, and `corvid run` runs it as native code. Before, any table operation kept the whole program on the interpreter.

```corvid
database library:
    engine: sqlite
    location: "library.db"

table Shelf in library:
    key shelf: Int
    title: String
    tags: List<String>

agent main() -> String:
    return match Shelf.get(1):
        Some(s) -> s.title
        None -> "absent"
```

- The row comes back exactly as on the interpreter: the same values, the same `None` for a key with no row, and the same message for a table that has not been created yet.
- Still on the interpreter, each refused by name when you build: writing (`insert`, `add`, `save`, `delete`), queries, `atomic:`, a `try` around a read, a `grounded` table, and a table with a column that holds a `Secret`, an `Embedding` or a `Grounded` value.
- A library, a built server and a job runner refuse a read by name for now. Each is listed on the roadmap.
