# `range` in a built program

A program built with `corvid build` can loop over a range of whole numbers:

```corvid
agent main() -> Int:
    total = 0
    for i in range(0, 5):
        total = total + i
    return total
```

`range(start, end)` gives the numbers from `start` up to, not including, `end`, as on the interpreter.
