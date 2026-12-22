# A `Float` too small to hold is refused, not made zero

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A number sent for a `Float` that is not zero but reads as zero is now refused with `400`, where it was taken as `0.0`. It is refused the same way in a JSON body, a query, a form, a path, a flag or `--json` of `corvid act`, and by `T.from_json(text)`, on `corvid serve` and a built server alike:

```corvid
type Reading:
    level: Float
```

| Sent as `level` | Before | Now |
| --- | --- | --- |
| `1e-500`, `-1e-500`, `2e-324` | taken as `0.0` (or `-0.0`) | refused: `Write 0, or a number no nearer to zero than 5e-324.` |
| `1e400` in a query, a form, a path or a flag | refused: `Write a number.` | refused: `Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.` |

A refused entry's `value` is the number as it was sent (`1e-500`), and its `found` is `the number 1e-500, too near zero to hold`. Zero however it is written (`0`, `0.0`, `-0.0`, `0e5`), and a number a `Float` holds only rounded (`1e-320`, held as the nearest float and written back as `1e-320`; `5e-324`, the smallest `Float` above zero), are taken as before.

The reasons, and the alternatives that were not chosen, are in [the proposal](../proposals/a-float-too-small-to-hold-is-refused.md).

## Who is affected

A caller that sends a `Float` so small it read as zero, and relied on it reading as zero. Such a caller is now answered `400`; send `0`.

## What to do

Send `0` where zero is meant.
