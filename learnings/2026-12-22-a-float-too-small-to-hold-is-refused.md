# A `Float` too small to hold is refused, not made zero

A number sent for a `Float` that is not zero, but is too near zero for a `Float` to hold, is refused. It used to be read as `0.0`:

```corvid
type Reading:
    level: Float
```

Sending `{"level": 1e-500}` is answered `400`:

```json
{"found":"the number 1e-500, too near zero to hold", "message":"Write 0, or a number no nearer to zero than 5e-324.", "value":1e-500, ...}
```

The same sentence is said for a query, a form, a path, a flag of `corvid act`, `corvid act --json` and `Reading.from_json(text)`, on `corvid serve` and a built server alike.

What is still taken:

- zero however it is written: `0`, `0.0`, `-0.0`, `0e5`;
- a number a `Float` holds rounded, as it holds `0.1` rounded: `1e-320` is held as the nearest float, and `5e-324` is the smallest number above zero a `Float` holds.

A number too large for a `Float` (`1e400`) sent as text in a query, a form, a path or a flag is told `Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.`; it used to be told `Write a number.`. In a JSON body it is refused as JSON that cannot be read, as before.

A program's own `"1e-500".parse_float()` still reads `0.0`.

Why, and what else was considered: [the proposal](../docs/proposals/a-float-too-small-to-hold-is-refused.md).
