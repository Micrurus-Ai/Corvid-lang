# A built binary builds a conflict and reads one with `match`

2026-12-16

A table write that does not happen answers with a conflict: `Changed(current)`, `Deleted` or `Taken(holder)`. A built binary could not hold one. It now builds each case, carries it in a `Result`, reads it with `match`, and writes it to JSON and reads it back:

```corvid
type Book:
    title: String
    copies: Int

calc told(result: Result<Book, Conflict<Book>>) -> String:
    return match result:
        Ok(saved) -> "saved " + saved.title
        Err(Changed(current)) -> "changed; " + current.copies.to_string() + " left"
        Err(Deleted) -> "removed"
        Err(Taken(holder)) -> "held by " + holder.title

agent main() -> String:
    return told(Err(Changed(Book("Dune", 2))))
```

This answers `changed; 2 left` under `corvid run` and as a built binary. The interpreter always ran it.

A program that returns a conflict from `main` prints the same JSON both ways.

**Not yet in a built binary:** the table writes that produce a conflict (`insert`, `add`, `save`, `delete`). `corvid build` still refuses a program that reads or writes a table, and says so; `corvid run` runs it. A conflict cannot be given to `main` on the command line of a built binary.
