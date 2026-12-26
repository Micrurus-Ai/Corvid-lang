# Changing a helper starts a durable conversation again

A durable job's function-calling prompt names its saved conversation by each function's source. That name now also covers every function the given one calls, and the functions those call, on both engines. So after a deploy that changes a helper, a resumed job starts the conversation again rather than reading results the old helper gave.

```corvid
calc count_for(sku: String) -> Int:
    return 3

calc stock_of(sku: String) -> Int:
    return count_for(sku)

prompt answer(question: String, look_up: (String) -> Int) -> String:
    """Answer {question}."""

agent main() -> String:
    return answer("How many blue mugs are there?", stock_of)
```

- Changing `count_for` renames `stock_of`'s conversation, just as changing `stock_of` does.
- A lambda is named the same way: a helper it calls is part of its name.
- A function that calls nothing else is named as before.
