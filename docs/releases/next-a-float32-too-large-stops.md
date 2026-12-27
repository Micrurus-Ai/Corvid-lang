# A `Float` too large for a `Float32` stops

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

`Tensor.float32(values, shape)` stops the run when a value is past the largest `Float32` (about `3.4028235e38`), on the interpreter and in a built program alike. It made that element an infinity.

```corvid
agent main() -> Tensor<Float32, [n]>:
    big = 1e39
    return Tensor.float32([1.0, big], [2])
```

| Value | Before | Now |
| --- | --- | --- |
| `1e39`, `-1e39` | an infinity | the run stops: ``Float overflow: `1e39` does not fit in a Float32 (the largest is 3.4028235e38)`` |
| `3.0e38` | the nearest `Float32` | unchanged |
| `1e-50` | `0.0` | unchanged: a value too small rounds to the nearest `Float32`, or `0.0`, as in other languages |

This is the promise `Float` arithmetic keeps since the previous release (a `Float` operation whose answer is not a finite number stops), carried to the one other way a program made a number that is not finite. The same refusal now applies where a `Float` becomes a `Float32` elsewhere:

- `T.from_json(text)` for a type with a `Float32` tensor field: a number past the range is refused with the sentence above, where it said "holds a value of another type". A trace that recorded such a tensor is refused the same way, as it was.
- An embedding service whose reply holds a number past the `Float32` range is a failed call (`AdapterFailed`), where the number became an infinity.
- A stored PostgreSQL vector whose text is past the range, `inf` or `NaN` is refused when read back.

## Who is affected

A program that passed `Tensor.float32` a value past about `3.4e38` and used the infinity it got. Such a program now stops.

## What to do

Keep values within the `Float32` range before building the tensor, or use `Tensor.float64`.
