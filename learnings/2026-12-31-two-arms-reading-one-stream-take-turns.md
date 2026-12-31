# Two arms reading one stream take turns

When `parallel:` arms, or the runs of a `parallel for`, read the same stream, each item goes to exactly one of them. A reader that asks while another is waiting for an item waits its turn. This now holds in a built program as it did on the interpreter:

```corvid
agent main() -> Int:
    s = numbers()
    parallel:
        a = drain(s)
        b = drain(s)
    return a + b
```

`a` and `b` together count every item of `numbers()` once, however the arms split them.

A `parallel:` block and a `parallel for` that call the same agent also run in one built program now. Before, the built program stopped at the block.
