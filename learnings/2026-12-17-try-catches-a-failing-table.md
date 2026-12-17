# A `try` catches a failing database in a built program

A database that fails, because it cannot be reached or its tables were never made, is an outage. A `try` now catches it in a program built with `corvid build`, as it does under `corvid run`:

```corvid
agent shown(id: Int) -> String:
    return match Shelf.get(id):
        Some(s) -> s.title
        None -> "absent"

agent main() -> String:
    return try shown(1) else "the shelf could not be read"
```

The `try` can wrap the table operation itself (`try Shelf.get(id) else None`) or an agent that reaches one, and works for writes (`insert`, `add`, `save`, `delete`) as for `get`. A failure nothing catches still stops the program, as on the interpreter.
