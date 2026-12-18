# A method's result is grounded only when what went into it has a source

2026-12-17

A built-in method now follows the rule an operator already did. Its result is grounded when its receiver or an argument is, and every other value that goes into it is grounded or written in the program:

```corvid
agent main(note: String) -> Grounded<String>:
    return find("refunds").replace("limited", note)
```

```text
[E0267] error: this value has no source, so the result is not the `Grounded<String>` this returns
```

- Before, this compiled: `find(...)` alone made the result grounded, and `note`, which has no source, left inside it.
- An argument goes into the result when it can become part of it: text added to text, an item added to a list, the function `map` applies. One that only chooses (a position, a length, a key, a test) does not count: `find("refunds").substring(0, n)` stays grounded.
- The receiver always goes in: `note.replace("NAME", find("refunds"))` is plain.
- Where the result is not claimed as grounded, the line is ordinary code and returns plain text, on the interpreter and in a built program alike. Inside `@grounded_pure` it is refused, as an operator with an unsourced operand is.
- Not yet: a name bound to a literal (`head = "Summary: "`) does not count as written in the program. Write the literal in place.
