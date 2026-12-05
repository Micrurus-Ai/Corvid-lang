# 2026-12-05: grounded numbers in records, lists and options in a native binary

`corvid build` now compiles a program that keeps grounded numbers inside other values:

```corvid
type Tally:
    label: String
    seen: Grounded<Int>

counts = [count_in(a), count_in(b)]       # List<Grounded<Int>>
counts.append(counts[0] + counts[1])
tally = Tally("reports", counts[2])
best = counts.first()                     # Option<Grounded<Int>>
```

Each number keeps its own sources while it is stored and when it is read back.

Still on the interpreter only, each refused by `corvid build` with its name:

- assigning into an existing slot (`tally.seen = n`, `counts[0] = n`);
- `contains`, `sort`, `reverse`, `slice`, `join` and `map` on a list of grounded numbers, and `==` on a record or list that holds one;
- a grounded number inside a map;
- writing such a value as JSON (returning it from a route or printing it).

A grounded value read back out of a list or a record can be returned from an agent as `Grounded<T>` when everything the list or record was built from has a proven source (fixed the same day). A list that mixes proven and unproven grounded values is no longer accepted as grounded.
