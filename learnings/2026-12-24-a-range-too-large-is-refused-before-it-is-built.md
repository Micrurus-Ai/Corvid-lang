# A range no list can hold stops with a sentence

`range(start, end)` asked for more numbers than any list can hold, such as `range(0, 9223372036854775807)`, now stops with one sentence on `corvid run`, `corvid serve` and a built program:

```text
`range(0, 9223372036854775807)` asks for 9223372036854775807 numbers, more than a list can hold (at most 1152921504606846972)
```

A built program adds the line. Before, the interpreter crashed while allocating, and a built program aborted with no message.

A range that a list could hold but no machine could supply memory for is covered too, since the same day: see [a range memory cannot supply](2026-12-24-a-range-memory-cannot-supply-is-refused-by-name.md). A `for` loop over a range still builds the whole list before it starts.
