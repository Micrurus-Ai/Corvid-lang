# A range memory cannot supply stops with a sentence

`range(start, end)` with a count a list can hold but no machine could supply memory for, such as `range(0, 1000000000000000000)`, now stops with one sentence on `corvid run`, `corvid serve` and a built program:

```text
there is not enough memory to build `range(0, 1000000000000000000)`, a list of 1000000000000000000 numbers
```

A built program adds the line. A built server ends the action's record and charges it, as it does for any other runtime error. Before, the interpreter aborted with "memory allocation failed", and a built program exited with "out of memory" without ending the record.

The sentence comes when the system refuses the memory, which it always does for a size past what the machine can address. On a system that promises memory it does not have, such as Linux by default, a smaller range that still does not fit the machine may be granted, and the operating system then ends the process while the list is filled, with no sentence. A `for` loop over a range holds no list since the same day ([a loop over a range counts without a list](2026-12-24-a-loop-over-a-range-counts-without-a-list.md)), so this concerns a range kept as a value.
