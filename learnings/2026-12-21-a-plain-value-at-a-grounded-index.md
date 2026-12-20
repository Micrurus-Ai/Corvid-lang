# A plain value stored at a grounded index

A list slot chosen by a grounded index holds what the list holds, so a plain value is stored there, on the interpreter and in a built program:

```corvid
counts = [0, 0, 0]
at = shelf("finches")      # Grounded<Int>
counts[at] = 9
counts[at] += 1
```

A map works the same way with a grounded key. Only the choice of slot came from a source, so what is stored is not grounded by it. Reading the slot back through the same index is still grounded. A value the list cannot hold is refused in the list's terms ("expected `Int`, got `String`").
