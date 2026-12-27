# A large map is fast in a built program

A map in a program built with `corvid build` finds a key directly now, however many entries it holds. Before, it checked every entry, so a map of 20,000 entries took most of a second to build. It now takes a few hundredths (three runs on one machine).

```corvid
agent main() -> Int:
    counts: Map<String, Int> = {}
    for i in range(0, 20000):
        counts["key " + i.to_string()] = i
    return counts.length()
```

Nothing a program can see changes. A map keeps the order its keys were first set in, and keys that are equal by value are one key: `prices[1.0]` and `prices[1.00]` are the same entry.
